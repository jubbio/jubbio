use anyhow::{Context, Result};
use util::ResultExt;
use windows::Win32::{
    Foundation::HMODULE,
    Graphics::{
        Direct3D::{
            D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
        },
        Direct3D11::{
            D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_DEBUG, D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
            D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
            ID3D11DeviceContext,
        },
        Dxgi::{
            CreateDXGIFactory2, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_DEBUG,
            DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
        },
    },
};
use windows::core::Interface;

pub(crate) fn is_software_adapter(desc: &DXGI_ADAPTER_DESC1) -> bool {
    // The display-capable Microsoft Basic Render Driver can omit the software flag.
    (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0
        || (desc.VendorId, desc.DeviceId) == (0x1414, 0x008c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn basic_render_driver_is_software_even_without_the_dxgi_flag() {
        let basic = DXGI_ADAPTER_DESC1 {
            VendorId: 0x1414,
            DeviceId: 0x008c,
            ..Default::default()
        };
        assert!(is_software_adapter(&basic));
        assert!(is_software_adapter(&DXGI_ADAPTER_DESC1 {
            Flags: DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32,
            ..Default::default()
        }));
        assert!(!is_software_adapter(&DXGI_ADAPTER_DESC1 {
            VendorId: 0x80ee,
            DeviceId: 0xbeef,
            ..Default::default()
        }));
    }
}

pub(crate) fn try_to_recover_from_device_lost<T>(
    mut f: impl FnMut() -> Result<T>,
    on_success: impl FnOnce(T),
    on_error: impl FnOnce(),
) {
    let result = (0..5).find_map(|i| {
        if i > 0 {
            // Add a small delay before retrying
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        f().log_err()
    });

    if let Some(result) = result {
        on_success(result);
    } else {
        on_error();
    }
}

#[derive(Clone)]
pub(crate) struct DirectXDevices {
    pub(crate) adapter: IDXGIAdapter1,
    pub(crate) dxgi_factory: IDXGIFactory6,
    pub(crate) device: ID3D11Device,
    pub(crate) device_context: ID3D11DeviceContext,
}

impl DirectXDevices {
    pub(crate) fn new() -> Result<Self> {
        let benchmark = std::env::var_os("JUBBIO_BENCH").is_some_and(|page| !page.is_empty());
        let benchmark_gpu = if benchmark {
            std::env::var("JUBBIO_BENCH_GPU").unwrap_or_default()
        } else {
            String::new()
        };
        let warp = match benchmark_gpu.as_str() {
            "" | "auto" | "10_1" => false,
            "warp" => true,
            _ => anyhow::bail!("JUBBIO_BENCH_GPU must be auto, 10_1, or warp"),
        };
        // 4x MSAA requires Direct3D Feature Level 10.1 or better.
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1];
        let feature_levels = if benchmark_gpu == "10_1" {
            &levels[2..]
        } else {
            &levels[..]
        };
        let debug_layer_available = check_debug_layer_available();
        let dxgi_factory = get_dxgi_factory(debug_layer_available).context("Creating DXGI factory")?;
        let (adapter, device, device_context, feature_level) = if warp {
            let (device, context, level) = get_device(None, debug_layer_available, feature_levels)
                .context("Creating software Direct3D device")?;
            let adapter = unsafe { device.cast::<IDXGIDevice>()?.GetAdapter()?.cast()? };
            (adapter, device, context, level)
        } else {
            get_adapter(&dxgi_factory, debug_layer_available, feature_levels, benchmark)
                .context("Getting DXGI adapter")?
        };
        {
            let level = match feature_level {
                D3D_FEATURE_LEVEL_11_1 => "11_1",
                D3D_FEATURE_LEVEL_11_0 => "11_0",
                D3D_FEATURE_LEVEL_10_1 => "10_1",
                _ => unreachable!(),
            };
            log::info!("Created device with Direct3D feature level {level}.");
            if benchmark {
                eprintln!(
                    "bench-d3d11 mode={} feature_level={level} structured_buffers=true",
                    if benchmark_gpu.is_empty() {
                        "auto"
                    } else {
                        &benchmark_gpu
                    }
                );
            }
        }

        Ok(Self {
            adapter,
            dxgi_factory,
            device,
            device_context,
        })
    }
}

#[inline]
fn check_debug_layer_available() -> bool {
    #[cfg(debug_assertions)]
    {
        use windows::Win32::Graphics::Dxgi::{DXGIGetDebugInterface1, IDXGIInfoQueue};

        unsafe { DXGIGetDebugInterface1::<IDXGIInfoQueue>(0) }
            .log_err()
            .is_some()
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

#[inline]
fn get_dxgi_factory(debug_layer_available: bool) -> Result<IDXGIFactory6> {
    let factory_flag = if debug_layer_available {
        DXGI_CREATE_FACTORY_DEBUG
    } else {
        #[cfg(debug_assertions)]
        log::warn!("Failed to get DXGI debug interface. DirectX debugging features will be disabled.");
        DXGI_CREATE_FACTORY_FLAGS::default()
    };
    unsafe { Ok(CreateDXGIFactory2(factory_flag)?) }
}

#[inline]
fn get_adapter(
    dxgi_factory: &IDXGIFactory6,
    debug_layer_available: bool,
    feature_levels: &[D3D_FEATURE_LEVEL],
    benchmark: bool,
) -> Result<(IDXGIAdapter1, ID3D11Device, ID3D11DeviceContext, D3D_FEATURE_LEVEL)> {
    // DirectComposition can present a low-power adapter on hybrid systems.
    // Preserve normal adapter selection on failure, including software fallback.
    if std::env::var("JUBBIO_UI_GPU").as_deref() == Ok("low-power")
        && let Ok(adapter) = unsafe {
            dxgi_factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)
        }
        && unsafe { adapter.GetDesc1() }.is_ok_and(|desc| !is_software_adapter(&desc))
        && let Ok((device, context, level)) = get_device(Some(&adapter), debug_layer_available, feature_levels)
    {
        return Ok((adapter, device, context, level));
    }
    for adapter_index in 0.. {
        let adapter: IDXGIAdapter1 = unsafe { dxgi_factory.EnumAdapters(adapter_index)?.cast()? };
        if let Ok(desc) = unsafe { adapter.GetDesc1() } {
            let gpu_name = String::from_utf16_lossy(&desc.Description)
                .trim_matches(char::from(0))
                .to_string();
            log::info!("Checking GPU: {gpu_name}");
            if benchmark {
                eprintln!(
                    "bench-dxgi candidate={adapter_index} name={gpu_name:?} vendor={:#06x} device={:#06x} flags={:#x} dedicated_vram_mib={}",
                    desc.VendorId,
                    desc.DeviceId,
                    desc.Flags,
                    desc.DedicatedVideoMemory / (1024 * 1024)
                );
            }
        }
        // Keep the tested device and its context. Creating a second device
        // initializes the same display driver twice during every startup.
        match get_device(Some(&adapter), debug_layer_available, feature_levels) {
            Ok((device, context, level)) => return Ok((adapter, device, context, level)),
            Err(error) => {
                if benchmark {
                    eprintln!("bench-dxgi rejected={adapter_index} error={error:#}");
                }
                log::error!("{error:#}");
            }
        }
    }

    unreachable!()
}

#[inline]
fn get_device(
    adapter: Option<&IDXGIAdapter1>,
    debug_layer_available: bool,
    feature_levels: &[D3D_FEATURE_LEVEL],
) -> Result<(ID3D11Device, ID3D11DeviceContext, D3D_FEATURE_LEVEL)> {
    let mut device: Option<ID3D11Device> = None;
    let mut context = None;
    let mut feature_level = D3D_FEATURE_LEVEL::default();
    let device_flags = if debug_layer_available {
        D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_DEBUG
    } else {
        D3D11_CREATE_DEVICE_BGRA_SUPPORT
    };
    unsafe {
        D3D11CreateDevice(
            adapter.map(std::ops::Deref::deref),
            if adapter.is_some() {
                D3D_DRIVER_TYPE_UNKNOWN
            } else {
                D3D_DRIVER_TYPE_WARP
            },
            HMODULE::default(),
            device_flags,
            Some(feature_levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut feature_level),
            Some(&mut context),
        )?;
    }
    let device = device.unwrap();
    let mut data = D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS::default();
    unsafe {
        device
            .CheckFeatureSupport(
                D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
                &mut data as *mut _ as _,
                std::mem::size_of::<D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS>() as u32,
            )
            .context("Checking GPU device feature support")?;
    }
    if data
        .ComputeShaders_Plus_RawAndStructuredBuffers_Via_Shader_4_x
        .as_bool()
    {
        Ok((device, context.context("Missing immediate Direct3D context")?, feature_level))
    } else {
        Err(anyhow::anyhow!(
            "Required feature StructuredBuffer is not supported by GPU/driver"
        ))
    }
}
