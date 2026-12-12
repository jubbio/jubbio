#import <AVFoundation/AVFoundation.h>
#import <CoreVideo/CoreVideo.h>
#include <stdbool.h>
#include <stdint.h>

typedef void (*CameraFrame)(void *, const uint8_t *, size_t, size_t, size_t, size_t);
typedef void (*CameraDevice)(void *, const char *, const char *);

@interface JubbioCamera : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate>
@property(nonatomic, strong) AVCaptureSession *session;
@property(nonatomic, strong) AVCaptureVideoDataOutput *output;
@property(nonatomic, strong) dispatch_queue_t queue;
@property(nonatomic) CameraFrame frame;
@property(nonatomic) void *context;
@end

@implementation JubbioCamera
- (void)captureOutput:(AVCaptureOutput *)output
    didOutputSampleBuffer:(CMSampleBufferRef)sample
    fromConnection:(AVCaptureConnection *)connection {
    CVPixelBufferRef pixels = CMSampleBufferGetImageBuffer(sample);
    if (!pixels || CVPixelBufferLockBaseAddress(pixels, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess)
        return;
    const uint8_t *base = CVPixelBufferGetBaseAddress(pixels);
    if (base) {
        self.frame(self.context, base, CVPixelBufferGetDataSize(pixels),
                   CVPixelBufferGetWidth(pixels), CVPixelBufferGetHeight(pixels),
                   CVPixelBufferGetBytesPerRow(pixels));
    }
    CVPixelBufferUnlockBaseAddress(pixels, kCVPixelBufferLock_ReadOnly);
}
@end

// A discovery session only returns the kinds it is asked for: list every kind of camera, built-in
// first. The availability checks are for the compiler; the app itself needs macOS 13.
static NSArray<AVCaptureDevice *> *jubbio_cameras(void) API_AVAILABLE(macos(10.15)) {
    NSMutableArray<AVCaptureDeviceType> *types =
        [NSMutableArray arrayWithObject:AVCaptureDeviceTypeBuiltInWideAngleCamera];
    if (@available(macOS 14.0, *)) {
        // USB and virtual cameras, and an iPhone used as one
        [types addObject:AVCaptureDeviceTypeExternal];
        [types addObject:AVCaptureDeviceTypeContinuityCamera];
    } else {
        [types addObject:AVCaptureDeviceTypeExternalUnknown];
    }
    if (@available(macOS 13.0, *)) {
        [types addObject:AVCaptureDeviceTypeDeskViewCamera];
    }
    return [AVCaptureDeviceDiscoverySession discoverySessionWithDeviceTypes:types
                                                                  mediaType:AVMediaTypeVideo
                                                                   position:AVCaptureDevicePositionUnspecified].devices;
}

void jubbio_camera_list(CameraDevice device, void *context) {
    @autoreleasepool {
        if (@available(macOS 10.15, *)) {
            for (AVCaptureDevice *camera in jubbio_cameras()) {
                device(context, camera.uniqueID.UTF8String, camera.localizedName.UTF8String);
            }
        }
    }
}

void *jubbio_camera_open(const char *deviceID, uint32_t height, CameraFrame frame, void *context) {
    @autoreleasepool {
        AVCaptureDevice *device = [AVCaptureDevice deviceWithUniqueID:[NSString stringWithUTF8String:deviceID]];
        if (!device) return NULL;
        NSError *error = nil;
        AVCaptureDeviceInput *input = [AVCaptureDeviceInput deviceInputWithDevice:device error:&error];
        if (!input) {
            NSLog(@"Jubbio camera input: %@", error);
            return NULL;
        }
        JubbioCamera *camera = [JubbioCamera new];
        camera.frame = frame;
        camera.context = context;
        camera.session = [AVCaptureSession new];
        camera.output = [AVCaptureVideoDataOutput new];
        camera.output.alwaysDiscardsLateVideoFrames = YES;
        camera.output.videoSettings = @{(__bridge NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA)};
        if (![camera.session canAddInput:input] || ![camera.session canAddOutput:camera.output])
            return NULL;
        [camera.session beginConfiguration];
        [camera.session addInput:input];
        [camera.session addOutput:camera.output];
        for (AVCaptureSessionPreset preset in @[
            height > 720 ? AVCaptureSessionPreset1920x1080 : AVCaptureSessionPreset1280x720,
            AVCaptureSessionPreset1280x720, AVCaptureSessionPreset640x480
        ]) {
            if ([camera.session canSetSessionPreset:preset]) {
                camera.session.sessionPreset = preset;
                break;
            }
        }
        [camera.session commitConfiguration];
        camera.queue = dispatch_queue_create("com.jubbio.camera.frames", DISPATCH_QUEUE_SERIAL);
        [camera.output setSampleBufferDelegate:camera queue:camera.queue];
        [camera.session startRunning];
        return (__bridge_retained void *)camera;
    }
}

bool jubbio_camera_running(void *handle) {
    @autoreleasepool {
        JubbioCamera *camera = (__bridge JubbioCamera *)handle;
        return camera.session.isRunning;
    }
}

void jubbio_camera_close(void *handle) {
    @autoreleasepool {
        JubbioCamera *camera = (__bridge_transfer JubbioCamera *)handle;
        [camera.output setSampleBufferDelegate:nil queue:NULL];
        [camera.session stopRunning];
        dispatch_sync(camera.queue, ^{});
    }
}
