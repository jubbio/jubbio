# Windows’ta soğuk başlangıç ölçümü

PowerShell 7 ile `jubbio-gpui` dizininde çalışın. Karşılaştırmayı aynı makinede,
aynı hesap, pencere boyutu ve derleme profiliyle yapın.

## Hesap gerektirmeyen kontroller

```powershell
cargo test --locked --bin Jubbio cold_start -- --nocapture --test-threads=1
```

`synthetic cache` satırı 80 sunucu, 2.400 kanal, 400 DM ve 800 arkadaş içeren
örnek kaydın bayt boyutunu, şifre çözme ve ayrıştırma süresini verir. Bu ölçüm
dosya okuma, işletim sistemi kimlik bilgisi deposu, GPUI çizimi ve ağı kapsamaz.
GPUI testleri görünür önbelleği, geciken bağlantı logosunu, hesap ayrımını,
geç dönen sonuçları ve listelerdeki ekleme, silme ve sıralama değişikliklerini kontrol eder.

`cached friends GPUI test layout` satırı, test penceresinin 1280 × 800 boyutuna
geçişinde geçen süreyi verir. Bu ölçüme uygulamanın başlatılması ve fiziksel ekrana
sunum dahil değildir. Testler, Nexus tanıtım şeridinin göründüğü ve gizlendiği
durumlarda başlık, gelen kutusu, arkadaşlar paneli ve DM satırının bağlantı öncesi
ve sonrasındaki konum ve boyutlarını karşılaştırır.

## Gerçek uygulama açılışı

Uygulama sistem tepsisinde açıksa önce normal şekilde çıkın. İkinci işlem
mevcut pencereyi etkinleştirir ve yeni bir başlangıç ölçümü sağlamaz.

```powershell
cargo build --release --locked --bin Jubbio
$env:JUBBIO_TRACE_STARTUP = '1'
try {
    Start-Process -FilePath (Resolve-Path './target/release/Jubbio.exe') -NoNewWindow -Wait
} finally {
    Remove-Item Env:JUBBIO_TRACE_STARTUP
}
```

İlk çalıştırmada oturum açıp sunucu ve DM listesinin güncellenmesini bekleyin.
Oturumu kapatmadan uygulamadan çıkın. Aynı yürütülebilir dosyayı yeniden
açarak en az beş kez ölçün. Her aşama için ortancayı ve en yavaş sonucu kaydedin.

| Günlük satırı | `main` başlangıcından itibaren geçen süre |
| --- | --- |
| `first-render` | GPUI ilk pencere içeriğini oluşturmaya başladı. Fiziksel ekran sunumunu ölçmez. |
| `cache` | Hesapla eşleşen şifreli kayıt arayüze ulaştı. |
| `auth` | Profil isteği başarılı ya da hatalı sonuçlandı. |
| `cache-after-profile` | Profil önce geldi. Diskten okunan listeler güncel profili koruyarak yüklendi. |
| `ready` | İlk geçerli soket verisi uygulandı. |

Normal bağlantıda ve geçici olarak çevrimdışıyken yeniden açılışı karşılaştırın.
Geçerli bir kayıt varsa normal Arkadaşlar ekranı görünür kalır. Bağlantı sırasında
seçilen sunucu veya DM, güncel listede kimliği hâlâ varsa açılır.
Kayıt yoksa 850 ms sonra bağlantı sürdüğü sürece ortadaki logo gösterilir. Ağ hatasında
yeniden deneme düğmesi görünür. Oturum reddedilirse önceki hesap ekranda kalmaz.

Yeni bağlantıda sunucu tam READY verisi gönderir. İstemci kayıtları kimlikleriyle
eşleştirerek değişenleri uygular. Eksik bölüm eski veriyi korur, açıkça gönderilen
boş liste o bölümdeki eski kayıtları kaldırır.
