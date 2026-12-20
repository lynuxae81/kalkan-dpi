# Kalkan DPI

**Türkçe** | [English](README.en.md)

İnternet sağlayıcılarının DPI (derin paket incelemesi) ile yaptığı engelleri telefonun içinde aşan, root gerektirmeyen bir Android uygulaması. Paketleri işleyen çekirdek Rust ile sıfırdan yazıldı; ciadpi, byedpi ya da zapret gibi harici bir araç kullanmaz.

Web sitesi: https://kalkan.lynux.dev

## Ne yapar

Uygulama Android'in VPN altyapısıyla trafiği telefondaki kendi TCP/IP yığınına alır. TLS ClientHello'daki site adını (SNI) ya da HTTP `Host` başlığını bulur ve seçili stratejiye göre paketi böler (split), sırasını değiştirir (disorder) ya da başlığı düzenler. Trafik başka bir sunucuya yönlendirilmez; bağlantılar doğrudan hedef siteye gider.

- **Otomatik strateji bulucu:** `strategies.json` içindeki 16 profili (Türkiye operatörleri dahil) gerçek bağlantıyla tek tek dener, ilerlemeyi canlı gösterir ve en hızlı çalışanı tek dokunuşla uygular.
- **Ağ tetikleyicileri:** Mobil veriye geçince açılır, seçtiğin Wi-Fi ağlarında kapanır; istersen cihaz açılışında başlar.
- **Şifreli DNS (DoH):** UDP/53 sorgularını yakalayıp Cloudflare, Google, Quad9 ya da özel bir DoH adresiyle çözer. Android'in Özel DNS ayarına gerek kalmaz. IPv6 sızıntısına karşı koruma var.
- **Uygulama filtreleri:** "İletişim ve tarayıcılar" (Discord ve yüklü tarayıcıları kendisi bulur), "Tüm uygulamalar" ya da kendi listen.
- **Hızlı Ayarlar kutucuğu:** Bildirim panelinden aç/kapa; etkin stratejinin adını gösterir.

## Kurulum

1. [Releases](../../releases/latest) sayfasından en yeni `Kalkan-DPI-vX.Y.Z.apk` dosyasını indir.
2. Android sorduğunda "bilinmeyen uygulamaları yükle" iznini ver.
3. Uygulamayı aç, VPN isteğini onayla ve bağlan.

Android 8.0 (API 26) ve üstü gerekir. APK, `arm64-v8a` ve `armeabi-v7a` işlemcili telefonlar içindir.

## APK'yı doğrulama

Resmi sürümler tek bir anahtarla imzalanır. İndirdiğin APK'nın sertifika parmak izi (SHA-256) şu olmalı:

```
a0340bda39ccd74172e57f002520ff9ab72b4ce97459506e6d179f3e3b334122
```

Kendin derlemek istersen gerekli adımlar [docs/gelistirici.md](docs/gelistirici.md) dosyasında.

## Lisans

GNU GPL v3.0 veya sonrası. Ayrıntılar: [LICENSE](LICENSE).
