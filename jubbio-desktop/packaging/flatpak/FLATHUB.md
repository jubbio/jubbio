# Jubbio Flatpak / Flathub

Uygulama kimliği: `com.jubbio.Jubbio` (jubbio.com alan adı → Flathub doğrulaması için `https://jubbio.com/.well-known/org.flathub.VerifiedApps.txt`).
Runtime: `org.gnome.Platform//49` (wry → WebKitGTK ve GTK3 gerektirdiği için freedesktop değil GNOME), SDK uzantıları `rust-stable` + `llvm20`.

> **Durum:** Hiçbir şey Linux'ta derlenmedi/çalıştırılmadı (geliştirme makinesi Windows). Repodaki Linux paketleme scriptleri de
> "henüz Linux'ta çalıştırılmadı" notu taşıyor. Aşağıdaki "Doğrulanmadı" listesi ilk Linux denemesinde gözden geçirilmeli.

## Dosyalar
| Dosya | Amaç |
|---|---|
| `com.jubbio.Jubbio.yml` | flatpak-builder manifesti |
| `com.jubbio.Jubbio.desktop` | başlatıcı + `x-scheme-handler/jubbio` |
| `com.jubbio.Jubbio.metainfo.xml` | AppStream (açıklama, OARS, sürümler, ekran görüntüleri) |
| `icons/com.jubbio.Jubbio-{128,256,512}.png` | `assets/desktop-app-logo.png`'den üretildi |
| `generate-cargo-sources.sh` | `Cargo.lock` → `cargo-sources.json` (flatpak-cargo-generator) |
| `update-webrtc-source.sh` | libwebrtc arşivinin sha256'sı ve düzeni |
| `build.sh` / `lint.sh` | yerel build+kurulum / metadata lint |
| `flathub.json` | yalnız x86_64 |

## CI
`.github/workflows/release-flatpak.yml` (sır gerektirmez) her etiket sürümünde `release.yml` içinden paralel çalışır ve PR'larda `packaging/flatpak/**` değişince tetiklenir. `publish` işine bağlı değil: Flatpak'i Flathub etiketten kendisi derler, bu iş manifestin derlendiğini kanıtlar. Yeşil görünene kadar libwebrtc `sha256` yer tutucusu doldurulmalı. Üçüncü taraf action'ı bir commit SHA'sına sabitle.

Açık depoda Flatpak derlemek: imzalama anahtarı (`JUBBIO_UPDATE_SIGNING_KEY`) bu işe verilmez; fork PR'larında sır zaten yoktur. Gömülü tek şey herkese açık güncelleme doğrulama anahtarıdır (`update_key.pub`).

## Linux'ta yerelde deneme
```sh
sudo apt install flatpak flatpak-builder appstream desktop-file-utils   # ya da dağıtımının karşılığı
flatpak install --user flathub org.flatpak.Builder
pip install aiohttp tomlkit PyYAML
cd jubbio-gpui/packaging/flatpak
./update-webrtc-source.sh        # çıkan sha256'yı manifestteki archive kaynağına yaz, strip-components'ı düzenin gösterdiğine göre ayarla
./lint.sh                        # desktop-file-validate, appstreamcli, flatpak-builder-lint manifest
./build.sh run                   # cargo-sources.json üretir, derler, kurar ve çalıştırır
```
Derleme uzun sürer (GPUI + libwebrtc C++ sarmalayıcıları + ~600 crate); `lib.rs` seviyesinde hata alırsan `flatpak-builder --keep-build-dirs` ile `.flatpak-builder/build/jubbio-1/` içinde `cargo` komutunu tekrar çalıştırabilirsin.

## Sandbox ile çakışan noktalar ve ne yapıldı
| Konu | Durum |
|---|---|
| Kendi kendini güncelleme (`updater/`, AppImage/zip değiştirme) | Flatpak içinde kapatıldı (`updater::enabled()` → false). Tepsideki "güncellemeleri denetle" yalnızca feed'e bakar ve sürüm adresini gösterir; Flathub sürümü gecikmeli olabilir. |
| `jubbio://` kaydı (`os/protocol.rs`, `~/.local/share/applications`) | Flatpak'te atlanır; `.desktop` dosyasındaki `MimeType` dışa aktarılır. |
| Oturumda otomatik başlatma (`os/autostart.rs`) | Flatpak'te Background portalı (`RequestBackground`, `autostart: true`) `gdbus` ile çağrılır; seçim `flatpak-autostart` işaret dosyasında tutulur. İlk çalıştırmada otomatik açılmaz (portal onay penceresi çıkar), kullanıcı ayardan açar. Linux'ta denenmedi; `gdbus`un runtime'da olduğu varsayıldı. |
| Tek örnek kilidi (`os/singleton.rs`, `kill -0 <pid>`) | Her `flatpak run` ayrı pid alanı kullanır; Flatpak'te `flock` tabanlı `acquire_flatpak` eklendi (ikinci başlatma `jubbio://` bağlantısını kuyruğa yazıp çıkar). `wmctrl` ile pencere öne alma sandbox'ta yok. |
| Anahtarlık (`keyring`) | Flatpak'in seccomp'u `keyctl`'i engelleyebileceği için Flatpak'te `main.rs` yalnızca Secret Service kullanan oluşturucuyu ayarlar; `--talk-name=org.freedesktop.secrets` verildi. Kalıcılık Linux'ta denenmeli. |
| Dosya seçici | GPUI Linux platformu xdg-desktop-portal (ashpd) kullanıyor; ek yetki yok. |
| URL açma (`xdg-open`) | Runtime'ın `xdg-open`'ı portala gider; `platform.rs` değişmedi. |
| "Klasörde göster" (`dbus-send … FileManager1`) | Yetki verilmedi → `xdg-open <klasör>` yedeğine düşer. |
| Oyun algılama / rich presence (`ps -eo comm`) | Sandbox diğer süreçleri göremez ve Flathub'ın kabul ettiği bir yolu yok. Flatpak'te tarama kapalı (`activity/processes.rs`), ayarlar sayfasında açıklama gösterilir. |
| Global kısayollar (push-to-talk) | `--features flatpak` ile derlenen sürümde Wayland'de xdg **GlobalShortcuts portalı** (`os/global_hook/portal.rs`); portal yoksa/hata verirse X11 `rdev` dinleyicisi. Davranış farkı: gerçek tuşu masaüstü belirler (ayardaki tuş yalnızca *önerilen tetikleyici*, masaüstü onay penceresi gösterir); fare tuşu ve tek başına modifier önerilemez. GNOME 48+/KDE gerekir. |
| Kamera | `--features flatpak` ile **kamera portalı + PipeWire** (`voice/capture/portal.rs`); `--device=all` gerekmez. Yalnız tek düzlemli ham formatlar (YUY2, NV12, BGRx/BGRA, RGB, BGR) yürütülür; yalnızca MJPEG sunan kamera çalışmaz. Liste tek "Kamera" girdisidir; izin penceresi yakalama başlarken çıkar. |
| Ekran paylaşımı sesi (`pactl`/`parec`) | `--socket=pulseaudio` var; runtime'da bu araçların bulunup bulunmadığı doğrulanmadı. |
| Overlay penceresi (always-on-top/click-through) | Yalnız X11 yolu var (`overlay/x11.rs`); Wayland'de zaten yok. |
| Tepsi (`ksni`) | `--talk-name=org.kde.StatusNotifierWatcher`; Flatpak'te `disable_dbus_name(true)` ile `StatusNotifierItem-<pid>-<id>` adı sahiplenilmez. |
| Bildirimler | Linux'ta sistem bildirimi hiç yok (`os/notifications` yalnız Windows); portal yetkisi gerekmez. |
| Veri/yapılandırma yolları | Zaten `XDG_DATA_HOME`/`XDG_CACHE_HOME` (platform.rs); Flatpak bunları `~/.var/app/com.jubbio.Jubbio/` altına yönlendirir. Mevcut Electron/AppImage verisi (`legacy_session`) taşınmaz. |
| Ağ erişimli derleme | `webrtc-sys/build.rs` libwebrtc'yi derlemede indirir; manifest bunu `LK_CUSTOM_WEBRTC` + `archive` kaynağıyla çevrimdışına çeker. |

## Doğrulanmadı / bilinen riskler
1. **libwebrtc önceden derlenmiş ikili.** Flathub genel olarak kaynaktan derlemeyi ister; Chromium'un libwebrtc'sini kaynaktan derlemek pratik değil. Gönderimde gerekçe yazılmalı, reddedilebilir. Arşivin iç düzeni (`strip-components`) ve sha256'sı henüz bilinmiyor (`0000…` yer tutucu).
2. `LK_CUSTOM_WEBRTC` ile `clang` + hermetik libc++ derlemesi (`webrtc-sys/build.rs`) SDK'da denenmedi; `llvm20` uzantısı yeterli olmayabilir.
3. `cargo-sources.json` üretilmedi (makinede python yok); `generate-cargo-sources.sh` Linux/CI'da çalışır. `vendor/*` path crate'leri git kaynağıyla gelir, bu yüzden Flathub'a **herkese açık bir kaynak** (şu an `github.com/jubbio/jubbio-client`) gerekir.
4. Manifestteki git `tag: v4.1.8` ve `commit` henüz yok.
5. Lisans: metainfo `AGPL-3.0-only` yazıyor (RPM spec'te `AGPL-3.0`); repoda `LICENSE` dosyası yok → **doğrulanıp ayarlanmalı**.
6. Ekran görüntüleri yer tutucu URL'ler (`https://jubbio.com/flatpak/screenshot-N.png`); gerçek görüntülerle değiştirilmeli.
7. OARS derecelendirmesi sohbet/ses odaklı varsayımdır; gözden geçirin.
8. Flatpak'e özel kod değişiklikleri (`platform::flatpak`, updater, protocol, autostart, singleton) Windows'ta `cargo check` ile derlendi; `singleton.rs`'teki `acquire_flatpak` ve diğer `cfg(unix)` kodu yalnız Linux'ta derlenir → Linux'ta `cargo check` şart.

## Flathub'a başvuru
1. Kaynak depo (dışa aktarılan masaüstü deposu: kökte `Cargo.toml` ve `shared/` olan) herkese açık olmalı; manifestteki `url` şu an `jubbio-client` yazıyor, doğru depo adresiyle değiştir; bir sürüm etiketi (`v4.1.8`) at, manifestteki `tag`/`commit`'i doldur.
2. `https://jubbio.com/.well-known/org.flathub.VerifiedApps.txt` (doğrulama belirteci Flathub'dan gelir; `com.jubbio.Jubbio` için `jubbio.com` alan adı doğrulaması).
3. `./lint.sh` temiz çıkana kadar düzelt (`flatpak-builder-lint manifest`, ardından `repo`).
4. `github.com/flathub/flathub` deposunu çatalla, **`new-pr` dalından** yeni dal aç; kökte `com.jubbio.Jubbio.yml`, `cargo-sources.json`, `flathub.json` bulunsun (yerel `icons/`, `.desktop` ve metainfo dosyaları git kaynağından kurulduğu için kopyalanmaz). PR başlığı `Add com.jubbio.Jubbio`.
5. PR'da bot (`flathubbot`) test derlemesi başlatır; gözden geçiren ekip yorum yapar (libwebrtc ikilisi, `--share=network`, `--talk-name` gerekçeleri). Kabul sonrası `flathub/com.jubbio.Jubbio` deposu verilir; sonraki sürümler orada manifest güncellenerek (veya `flatpak-external-data-checker` ile) yayınlanır.
6. Her sürümde metainfo'daki `<release>` girdisi ve sürüm notu güncellenmeli.
