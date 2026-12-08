# NylMod (`.nmd`) dosyaları

Mod Menü (Ayarlar → Gelişmiş → Mod Menü) `.nmd` uzantılı NylMod dosyalarını yükler. Bir `.nmd` dosyası
UTF-8 bir JSON belgesidir (en fazla 256 KB):

```json
{
  "nylmod": 1,
  "id": "kullanici.benim-modum",
  "name": "Benim Modum",
  "version": "1.0.0",
  "author": "Ben",
  "description": "Ne yaptığını anlatan kısa bir metin.",
  "features": {
    "show_deleted_messages": true
  },
  "theme": {
    "base": "custom",
    "accent_hue": 280,
    "mode": "dark",
    "intensity": "vivid"
  }
}
```

| Alan | Zorunlu | Açıklama |
|---|---|---|
| `nylmod` | evet | Biçim sürümü, şimdilik `1`. |
| `id` | evet | Küçük harf, rakam, `.`, `-` ve `_` (en fazla 64 karakter). Aynı kimlikle yüklenen mod eskisinin yerine geçer. |
| `name` | evet | Mod Menü'de görünen ad. |
| `version`, `author`, `description` | hayır | Bilgi amaçlı. |
| `features` | hayır | Açılacak özellikler (aşağıda). |
| `theme` | hayır | Mod açıkken uygulanan tema. |

## Özellikler

| Anahtar | Ne yapar |
|---|---|
| `show_deleted_messages` | Başkalarının sildiği mesajlar sohbette kalır, kırmızı çizgi ve "Silindi" etiketiyle gösterilir. |

Bilinmeyen özellik anahtarları yok sayılır ve Mod Menü'de "desteklenmiyor" olarak işaretlenir.

## Tema

| Anahtar | Değerler |
|---|---|
| `base` | `custom` (varsayılan), `dark`, `dark_v2`, `light`, `system` |
| `accent_hue` | `0`–`360` arası renk tonu, `-1` nötr. `base: custom` için gereklidir. |
| `mode` | `dark` veya `light` |
| `intensity` | `vivid` veya `pastel` |

Birden fazla temalı mod açıksa listede en üstteki geçerli olur. Tema Nexus gerektirmez.

`show-deleted-messages.nmd` uygulamayla birlikte gelen yerleşik moddur ve örnek olarak da kullanılabilir.
