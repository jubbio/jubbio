# Windows'ta kaynak ölçümü

PowerShell 7 ile `jubbio-gpui` dizininde çalıştırın. Karşılaştırma için aynı
derleme profilini, ekran ölçeğini, pencere boyutunu ve GPU'yu kullanın.
Ölçüm sırasında derlemelerin bitmiş olması ve test penceresinin önünde
başka bir pencere bulunmaması sonuçları daha tutarlı kılar.

```powershell
cargo build --locked --bin Jubbio
$app = './target/debug/Jubbio.exe'
$bench = './tools/windows/resource-bench.ps1'
& $bench -JubbioExe $app -Scenario shell -Idle -Seconds 10
& $bench -JubbioExe $app -Scenario shell -Idle -Pointer -Seconds 10
& $bench -JubbioExe $app -Scenario shell -Idle -Hover -Seconds 10
& $bench -JubbioExe $app -Scenario chat-history -Seconds 10
& $bench -JubbioExe $app -Scenario chat-history -CycleVisibility -Seconds 12
& $bench -JubbioExe $app -Scenario shell -Idle -VoicePreview 6 -Seconds 10
```

* `-Idle` sürekli kaydırmayı kapatır. Medya testi kendi zamanlı kaydırmasını
  kullanır. `bench-idle` satırlarında her saniye
  oluşturulan kare ve GPU'ya sunulan sahne sayıları yer alır.
* `-Pointer` yalnızca test penceresine yaklaşık 400 ms arayla iki komşu
  konum için fare olayı gönderir. Sistem imleci yerinde kalır.
* `-Hover` sol çubukla orta alan arasında geçiş yapar. İlk saniyeden
  sonra yeni çizim gözlenmezse hata verir. Bu kontrol 1280 × 773
  boyutunda ve %100 ölçekli test penceresi için ayarlandı.
* `-CycleVisibility` otomatik kaydırma sırasında pencereyi küçültür, geri
  getirir, gizler ve gösterir. İki duraklama ve iki yeniden başlama beklenir.
* `-VoicePreview` yalnızca geliştirme derlemesinde oda düzenini gösterir.
  Ses bağlantısı kurmaz. Kaydırma hızı için `chat-history` satırlarında
  başlangıçtan sonraki kare sürelerine bakın. Boşta geçen zamanlar FPS
  değerlendirmesine uygun değildir.

## Yerel ses odası

Yerel LiveKit sunucusunun yolunu ve bu bilgisayara atanmış yalıtılmış
bir IPv4 adresini belirleyin. Test 17880–17882 bağlantı noktalarını kullanır.
Bazı WebRTC yapılandırmalarında yalnızca 127.0.0.1 ile medya bağlantısı kurulamaz.

```powershell
$env:CARGO_PROFILE_TEST_OPT_LEVEL = '0'
$test = cargo test --locked --bin Jubbio --no-run --message-format=json |
    ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.profile.test -and $_.target.name -eq 'Jubbio' -and $_.executable } |
    Select-Object -Last 1 -ExpandProperty executable
$room = @{
    LiveKitServer = $serverPath
    MediaIP = $mediaIP
    TestBinary = $test
    RoomUi = $app
    Media = 'ptt'
}
& ./tools/gpu-share/loopback.ps1 @room
& ./tools/gpu-share/loopback.ps1 @room -RoomSeconds 30
```

İki sentetik istemci çift yönlü sesi ve altı bas-konuş döngüsünü test eder.
Uygulama üçüncü katılımcı olarak yalnızca dinleme izniyle bağlanır. Ses
çıkışında test tonu duyulabilir. Uygulamanın sayacı diğer katılımcıları
görmezse test hata verir. Uzun koşuda sentetik istemciler ayrıldıktan sonra
uygulama odada kalır. Son beş saniyenin CPU değeri bu durumu gösterir.

## Sayaçları okuma

| Sayaç | Anlamı |
| --- | --- |
| `PeakSampledPrivateWorkingSetMB` | Yaklaşık 100 ms aralıklarla alınan örneklerde yalnızca bu sürece ait fiziksel bellek zirvesi. Örnekler arasındaki daha kısa sıçramalar kaçabilir. |
| `SampledPrivateWorkingSetMB` | Son örnekteki özel fiziksel bellek. Windows bu sayacı desteklemiyorsa alan boş kalır. |
| `PeakWorkingSetMB` ve `FinalWorkingSetMB` | Paylaşılan kod ve eşlenmiş dosya sayfaları dahil Windows'un bildirdiği toplam fiziksel bellek zirvesi ve son değer. |
| `FinalPrivateCommitMB` | Sürece ayrılan özel sanal belleğin taahhüt edilen kısmı. Fiziksel bellekten farklıdır. |
| `CPUPercentOfOneCore` | İlk iki saniyeden sonra süreç CPU süresinin geçen zamana oranı. Bir mantıksal işlemcinin tamamı %100 eder. |
| `GPU3DBusyPercent` | İkinci saniye ile sürenin %80'i arasında bu sürecin en yoğun 3D motorundaki çalışma süresi oranı. Sürücü sayacı yoksa alan boştur. |
| `PeakSampledGpuLocalMB`, `PeakSampledGpuSharedMB` | DXGI'nin bildirdiği yerel ve yerel olmayan GPU bellek kullanımlarının örneklenen zirveleri. Windows çalışma kümesine doğrudan eklenmez. |
| `PeakSampledPlaybackMB` | Medya testinde oynatma için elde tutulan karelerin örneklenen en yüksek boyutu. |

Tüm MB değerlerinde 1 MB = 1.000.000 bayt. Ölçüm yalnızca başlatılan
uygulama sürecini kapsar. Yerel sunucu ve test istemcileri ayrı süreçlerdir.
Gerçek sunucudaki geçmiş, fotoğraflar, hareketli avatarlar, kamera, ekran
paylaşımı ve gömülü web içerikleri ayrıca ölçülmelidir.

## Windows ses çıkışı ve simge testleri

Yukarıdaki `$test`, `$serverPath` ve `$mediaIP` değişkenleriyle çalıştırın.
Windows'ta etkin bir ses çıkışı gerekir. Test sesi duyulabilir.

```powershell
& $test cached_pane_pins_only_its_visible_stills output_recovery::tests --test-threads=1
& $test windows_non_ducking_playout_lifecycle --ignored
& ./tools/gpu-share/loopback.ps1 -LiveKitServer $serverPath -MediaIP $mediaIP -TestBinary $test -Media ptt -OutputRecovery
```

Panel testi, önbellek sınırı aşılmışken aynı görünümü dört kez tekrarlatır.
Simgenin panel kapatılana kadar bellekte kalıp sonra bırakıldığını denetler.

`-OutputRecovery` iki sentetik katılımcı ses yayınlamaya başladıktan sonra
ayrı bir dinleyici sürecini odaya bağlar. İlk bağlantıda ve çıkıp hemen
geri girdiğinde dinleyicinin ilk listede kendisiyle birlikte üç kişiyi
gördüğünü ve yalnızca bir giriş efekti tetiklendiğini kontrol eder.

İlk girişte uygulama içinden sesi kapatıp açar. İkinci girişte dinleyicinin
Windows ses çıkışını iki kez durdurur. İlkinde WebRTC hata bildirimi gönderir,
ikincisinde uygulamanın durmuş çıkışı kendisinin algılamasını bekler.
Her kesintide seviyenin sıfırlandığını ve odaya yeniden bağlanmadan sesin
geri geldiğini doğrular. Süreler yalnızca dinleyici sürecinin Windows ses
oturumunda art arda beş ölçümde sinyal alınana kadar geçen zamanı gösterir.
Test fiziksel cihaz arızasını taklit etmez. Sistem ses düzeyi ve mikrofon
ayarları değişmez.

## Görsel ağırlıklı sunucu testi

`tools/windows/media-fixture.ps1` yerel FFmpeg ile dört farklı test deseni
hazırlar. 94 farklı URL ile ayrı disk önbelleği girdileri oluşturur. Girdiler
uygulamanın normal resim çözme, önbellek, oynatma ve çizim yollarından geçer.
Bu yöntem indirme hızı ve ağ sorunlarını ölçümün dışında tutar. Gerçek hesap,
üretim hizmeti ya da kişisel dosyalar kullanılmaz.

* Sunucu çubuğunda 24 simge ve mesajlarda 30 farklı hareketli avatar bulunur.
* 60 mesaj arasında 20 adet 1600 × 900 JPEG ve 20 adet 720 × 400 GIF vardır.
  Uygulama 48 mesaj konumunu iki yönde gezer. Sonra aynı görünümde bekler.
* Normal ayarda satırdaki avatarlar ancak üzerine gelindiğinde oynar.
  `-PlayAll` görünür hareketli avatarları aynı anda oynatır.
* `voice-media` senaryosunda metin kanalı açıkken yerel ses odasına girilir.
  Bas-konuş istemcileri altı döngü sonunda ayrılır. Arayüz bağlı kalır.
  `-ContinuousTalk` seçeneğiyle iki sentetik istemci ölçüm boyunca bağlı
  kalır. Biri sürekli konuşur, diğeri her saniye bas-konuşu açıp kapatır.
  Uygulama dinleyicidir. Bu seçenek için test programını yeniden derleyin.

Önce yukarıdaki `$app`, `$bench` ve ses testi için `$room` değişkenlerini
hazırlayın. Test çalıştırılan PowerShell oturumunda şu komutları kullanın.

```powershell
$previousCache = $env:JUBBIO_IMAGE_CACHE
try {
    $env:JUBBIO_IMAGE_CACHE = & ./tools/windows/media-fixture.ps1
    & $bench -JubbioExe $app -Scenario media-history -Idle -Seconds 26 -PlayAll
    & ./tools/gpu-share/loopback.ps1 @room -RoomSeconds 26 -MediaHistory
    & ./tools/gpu-share/loopback.ps1 @room -RoomSeconds 26 -MediaHistory -PlayAll
    & ./tools/gpu-share/loopback.ps1 @room -RoomSeconds 26 -MediaHistory -PlayAll -ContinuousTalk
} finally {
    [Environment]::SetEnvironmentVariable('JUBBIO_IMAGE_CACHE', $previousCache, 'Process')
}
```

`bench-media` satırlarında `still` sabit resimlerin, `posters` ilk karelerin,
`buffered` oynatma karelerinin piksel verisini bayt olarak verir. Paylaşılan
ilk kare yalnızca bir kez sayılır. `streams` bellekte tutulan oynatıcı
sayısıdır. Anlık sayaçlar farklı zamanlarda örneklendiği için en yüksek
değerleri toplamayın. Kod, GPU sürücüsü, ses motoru, çözücülerin geçici
alanları ve diğer bellek kullanımları bu üç sayacın dışındadır.

`-MemoryDetail` yalnızca test sürecinin fiziksel sayfalarını modül adına
göre gruplar. 250.000 bayttan küçük grupları yazmaz. Ayrıntılı sayım ek
süre alır. Kare süresi karşılaştırmalarında bu seçeneği kapalı tutun.
`-LowPower` arayüz için Windows'un düşük güç tercihine göre ilk donanım
adaptörünü dener. Test günlüğündeki `bench-gpu name` satırından kullanılan
adaptörü doğrulayın. Grafik sürücüsü ayarları değişmez.

## 4.2.6 ölçüm sonuçları

15 Aralık 2026 tarihinde Windows, NVIDIA GeForce RTX 3060 Laptop GPU,
300 Hz, 1280 × 773 DIP ve %100 ölçek kullanıldı. Ölçümler derlemeler
bittikten sonra alındı. Aşağıdaki karşılaştırmada değişiklik öncesi ve
sonrası aynı `dev` profili kullanıldı (`opt-level = 2`).

| Senaryo | Özel RAM zirvesi (MB) | Toplam RAM zirvesi (MB) | CPU (tek çekirdek %) | GPU 3D (%) |
| --- | ---: | ---: | ---: | ---: |
| Ana ekran, 8 sn | 41,75 → 31,08 | 100,00 → 87,02 | 1,31 → 0,00 | 0,000 → 0,000 |
| Aynı alanda 20 fare hareketi, 10 sn | 41,42 → 31,29 | 99,70 → 87,24 | 21,38 → 0,39 | 2,407 → 0,000 |
| 6 kişilik oda görünümü, 8 sn | 31,72 → 26,73 | 87,30 → 79,87 | 3,95 → 0,00 | 0,039 → 0,006 |
| Sürekli sohbet kaydırma, 3 × 10 sn | 43,80 → 38,26 | 103,28 → 95,69 | 106,74 → 107,63 | 1,680 → 1,669 |

Sıfır değerleri ölçüm aralığı ve sayaç hassasiyetiyle sınırlıdır.
Kaydırma satırında üç koşunun ortanca değerleri verildi. İlk iki saniye
çıkarıldığında kalan dokuz rapor aralığının ortanca FPS değeri 163'ten
166'ya çıktı. Aynı aralıkların p95 kare süreleri ortancası 7,34 ms'den
7,64 ms'ye yükseldi. Sürekli kaydırmada belirgin bir hızlanma görülmedi.

### Dağıtım derlemesi

| Senaryo | Özel RAM zirvesi (MB) | Toplam RAM zirvesi (MB) | CPU (tek çekirdek %) | GPU 3D (%) |
| --- | ---: | ---: | ---: | ---: |
| Ana ekran, 8 sn | 30,77 | 83,67 | 0,00 | 0,000 |
| Sol menüyle orta alan arasında 18 geçiş, 9 sn | 31,49 | 86,49 | 0,68 | 0,113 |
| Sürekli sohbet kaydırma, 10 sn | 37,78 | 98,48 | 105,86 | 2,128 |
| Yerel LiveKit odası, 7 sn | 43,00 | 115,82 | 22,07 | 0,881 |
| Aynı test, katılımcıların ayrılmasından sonra da devam eden 30 sn | 43,27 | 113,80 | 5,81 | 0,577 |

Dağıtım derlemesinde kaydırma sırasında ilk iki saniyeden sonraki üç
aralığın ortanca değeri 220 FPS, p95 kare sürelerinin ortancası 5,46 ms
oldu. Pencere küçültüldüğünde ve gizlendiğinde hem çizim hem sunum
sayacı sıfırda kaldı. Geri getirildiğinde ikisi de ilerledi.

Yedi saniyelik LiveKit koşusunda iki sentetik istemci altı bas-konuş
döngüsünde 602 gelen ses karesi ölçtü. Testin algıladığı en uzun sessiz
aralık 0 ms oldu. Arayüz üç katılımcı gördü. Bu ölçümde özel fiziksel
bellek 100 MB altında kaldı. Paylaşılan sayfalar dahil toplam fiziksel
bellek 100 MB sınırını geçti. Bu ilk testte medya geçmişi yoktu.

### Medya ve ses optimizasyonu sonrası

İlk denemede 26 saniyelik medya gezintisi ve altı bas-konuş döngüsüyle
326,59 MB toplam RAM zirvesi görüldü. Bu denemede başka derlemeler de
çalışıyordu. Aşağıdaki karşılaştırma derlemeler bittikten sonra aynı
bilgisayarda yapıldı. Medya testinde `-ContinuousTalk` ile 26 saniye
boyunca üç katılımcı bağlı kaldı. Normal ayarda mesajlardaki GIF'ler
oynatıldı. Hareketli avatarların tümünü oynatan testte `-PlayAll` kullanıldı.

Önceki ve sonraki uygulamalarda aynı medya testini çalıştırabilmek için
iki sürüm de `dev` profiliyle derlendi. Her iki sürümde test verileri ve
sayaçlar aynıydı. Tüm avatarların oynadığı satırlar üçer koşunun her sütun
için ayrı hesaplanan ortancasıdır. Diğer satırlar tek koşudur.

| Senaryo | Toplam RAM zirvesi (MB) | Özel RAM zirvesi (MB) | Oynatma kareleri (MB) | CPU (tek çekirdek %) | GPU 3D (%) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Normal, dev | 291,06 → 161,53 | 210,22 → 84,61 | 104,83 → 8,06 | 25,35 → 25,79 | 5,720 → 5,660 |
| Tüm avatarlar, dev | 319,00 → 165,71 | 243,49 → 92,16 | 128,42 → 10,05 | 40,13 → 34,01 | 5,981 → 6,622 |

Önceden aynı anda 41 oynatıcı tutuluyordu. Sonraki ölçümlerde örneklenen
sayı en fazla 12 oldu. Görüntü boyutları korunarak ilk kare paylaşımı ve
ekrandan çıkan animasyonların daha erken bırakılması sağlandı. Yoğun
testlerde yerel GPU bellek zirvesinin ortancası 51,54 MB'tan 46,89 MB'a
indi. GPU 3D kullanım aralıkları %4,598–6,920 ve %6,277–7,314 oldu.
Kare sunumu sayısının ortancası 751'den 741'e düşse de bu senaryoda
3D yükünde tutarlı bir düşüş ölçülmedi.

| Yeni dağıtım sürümü | Toplam RAM zirvesi (MB) | Son toplam RAM (MB) | Özel RAM zirvesi (MB) | CPU (tek çekirdek %) | GPU 3D (%) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sade ses odası, 7 sn | 106,14 | 106,11 | 38,77 | 21,04 | 1,520 |
| Normal, 26 sn | 157,26 | 136,60 | 87,67 | 21,22 | 5,500 |
| Tüm avatarlar, 26 sn | 163,13 | 136,19 | 89,05 | 29,27 | 6,375 |
| Tüm avatarlar, 60 sn | 160,96 | 134,84 | 90,71 | 19,75 | 5,698 |

26 saniyelik yoğun senaryoda toplam RAM zirvesi 160,43–164,43 MB aralığındaydı.
Üç koşuda da yerel istemciler 26 bas-konuş döngüsünü tamamladı.
Testte kaydedilen en uzun sessizlik 0 ms oldu. Bu test gerçek mikrofonu
ya da internet bağlantısındaki paket kaybını değerlendirmez.

60 saniyelik koşuda aynı geçmiş bir kez gezildi. Kaydırma durduktan sonra
son ekrandaki GIF ve avatar oynatılmaya devam etti. 30–60. saniyelerde
örneklenen toplam RAM 133,03–135,55 MB arasındaydı. Sonda iki oynatıcı
ve 4,87 MB oynatma karesi kaldı. Bu koşuda 60 bas-konuş döngüsünde
6.019 gelen ses karesi ve 0 ms en uzun sessizlik ölçüldü.

Sade ses odası için ayrıca alınan sayfa dökümünde 4. saniyede yaklaşık
103,7 MB toplam ve 36,8 MB özel RAM görüldü. Uygulama dosyasından
20,9 MB, iki NVIDIA sürücü modülünden toplam 12,1 MB sayfa eşlenmişti.
Bu makinede düşük güç seçimiyle AMD adaptöründe aynı 7 saniyelik oda
133,29 MB'a çıktı. Varsayılan adaptör seçimi korundu.

Dağıtım sürümünde sade ses odasının önceki zirvesi aynı oturumda 108,95 MB
idi. 10 saniyelik sürekli metin kaydırmasında toplam RAM zirvesi
92,38 MB'tan 88,40 MB'a indi. İlk iki saniye sonrasındaki üç aralıkta
ortanca hız 243 → 246 FPS, ortanca p95 kare süresi 4,83 → 4,68 ms oldu.
Paylaşılan sayfalar dahil 100 MB hedefi ses odasında karşılanmadı.

### Doğrulama notları

Test önbelleği ayrı bir dizine yönlendirilerek tek iş parçacığında
630 test geçti, 25 test varsayılan olarak atlandı. Paralel koşuların
birinde iki yerel HTTP testi Windows soketinden `WouldBlock` aldı ve
ad stili toplu istek testi beklenmedik bir bekleyen istek gördü. Üçü
birlikte yeniden paralel çalıştırıldığında geçti. Windows font testinde
134 adın tamamı bulundu. Derlemeler sürerken bir bas-konuş denemesinde
giden ses kontrolü başarısız oldu. Derleme sonrası tablodaki tüm ses
ölçümlerinde aynı kontroller geçti.

### Simge ve ses kesintisi düzeltmesinden sonraki kontroller

15 Aralık 2026 tarihli ikinci karşılaştırmada dikey menü
(`JUBBIO_NAV=vertical`), 1200 × 1940 test penceresi ve ayrı bir test
önbelleğinde 1600 × 1600 JPEG dosyaları kullanıldı. Resimlerin aynı anda
görünen kısmı yaklaşık 9,27 MB'a ulaştı ve 6 MiB önbellek sınırı aşıldı.
İki kaydırma koşusunda ilk 1,9 saniyeden sonra, yalnızca deneme penceresinin
solundaki 60 × 320 piksellik sabit simge alanı örneklendi. Önceki sürümde
470 örneğin 21'inde bütün simgeler kayboldu. Yeni sürümde 480 örneğin
hiçbirinde kaybolmadı. Bu sayım sunucu simgelerini kapsar. DM paneli
aynı GPUI görünüm önbelleğini kullanır.

Windows çıkış testinde iki kesintinin ardından sinyal 371 ve 373 ms içinde
tekrar ölçüldü. Bağlantı yenilenmedi. Dört döngülü yerel ses aygıtı
başlatma ve kapatma testi de geçti. Test sunucusunda kabul edilen HTTP
soketi açıkça bloklayan moda alındıktan sonra tek iş parçacığında 633
test geçti, 26 test varsayılan olarak atlandı.

Standart medya verileriyle 26 saniyelik kesintisiz konuşma testlerinde
toplam RAM zirvesi dikey menü ve normal avatar ayarında 151,87 MB,
varsayılan menü ve tüm hareketli avatarlarla 165,52 MB oldu.
İki koşuda da bas-konuş testinin algıladığı en uzun sessizlik 0 ms idi.
