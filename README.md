# FastDL Studio

Windows için Rust ile yazılmış indirme yöneticisi ve ona bağlanan Chrome eklentisi.

- Çok parçalı HTTP indirme (dosya başına 16 bağlantıya kadar), duraklatma ve devam ettirme
- yt-dlp ile YouTube, X ve diğer sitelerden video veya MP3 indirme
- İndirme sırası, zamanlayıcı, hız sınırı, kategori klasörleri
- İsteğe bağlı Cloudflare WARP veya proxy üzerinden indirme
- Chrome eklentisi: sayfadaki videoyu tek tıkla indirme ve Chrome indirmelerini yakalama

## Kurulum

Gerekenler: Windows 10/11, [Rust](https://rustup.rs), WebView2 (Windows 11'de hazır gelir).

```powershell
cargo build --release
```

Oluşan dosya: `target\release\fastdl-rust.exe`. Uygulama ilk açılışta `fastdl://` bağlantısını Windows'a kaydeder.

Video indirmek için şu araçlar proje klasöründeki `bin\` içinde veya `PATH` üzerinde bulunmalıdır:

| Araç | Ne için |
| --- | --- |
| [yt-dlp.exe](https://github.com/yt-dlp/yt-dlp/releases) | Video sitelerinden indirme (zorunlu) |
| [ffmpeg.exe](https://ffmpeg.org/download.html) | Görüntü ve sesi birleştirme, MP3'e çevirme |
| [Node.js](https://nodejs.org) | yt-dlp'nin bazı sitelerde ihtiyaç duyduğu JavaScript çalıştırıcısı |
| aria2c.exe | İsteğe bağlı alternatif indirici |

## Chrome eklentisi

1. `chrome://extensions` sayfasını açın ve **Geliştirici modu**nu etkinleştirin.
2. **Paketlenmemiş öğe yükle** ile bu depodaki `extension` klasörünü seçin.

Eklentiyi güncelledikten sonra aynı sayfadaki yenile düğmesine basın ve açık sekmeleri yenileyin.

Eklenti uygulamayla `127.0.0.1:48123` üzerinden konuşur. Uygulama kapalıysa onu açar ve indirmeyi açılınca ekler. Uygulama, eklenti ve kendi arayüzü dışındaki web sitelerinden gelen istekleri reddeder.

## Klasörler

| Klasör | İçerik |
| --- | --- |
| `src/` | Rust uygulaması: indirme motorları, sıra yönetimi, yerel sunucu |
| `ui/` | Uygulama arayüzü (derlemede exe içine gömülür) |
| `extension/` | Chrome eklentisi |
| `data/` | Ayarlar ve indirme geçmişi; çalışırken oluşur, depoya eklenmez |

Yalnızca indirme hakkına sahip olduğunuz içerikleri indirin.

## Lisans

[MIT](LICENSE)
