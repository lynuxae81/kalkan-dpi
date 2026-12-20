# Kalkan DPI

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

## Derleme

Gerekenler: JDK 17, Android SDK, NDK `25.1.8937393`, Rust (stable) ve [cargo-ndk](https://github.com/bbqsrc/cargo-ndk).

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk

# Rust testleri
cd rust && cargo test --workspace && cd ..

# APK (Gradle, Rust çekirdeğini cargo-ndk ile kendisi derler)
cd android && ./gradlew assembleFossRelease
```

APK `android/app/build/outputs/apk/foss/release/` altına çıkar. Rust adımını atlayıp hazır `.so` dosyalarını kullanmak için `-Pkalkan.skipRust=true` ekle.

İki sürüm var:

| | `foss` | `play` |
|---|---|---|
| Kapalı kaynak bağımlılık | yok | yalnızca Google Play Billing |
| Strateji bulucu ve ağ tetikleyicileri | açık | Pro |

Mimari ayrıntılar için [ARCHITECTURE.md](ARCHITECTURE.md).

## Sürüm yayınlama

İmzalı APK'yı [GitHub Actions](.github/workflows/release.yml) üretir.

1. Anahtarı bir kez oluştur: `powershell -ExecutionPolicy Bypass -File scripts\keystore-olustur.ps1`
2. Repo > Settings > Secrets and variables > Actions altına `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD` ekle.
3. `android/app/build.gradle.kts` içinde `versionCode` ve `versionName` değerlerini artır.
4. Etiketle ve gönder:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```

Actions sekmesinden "Release APK" iş akışını elle çalıştırırsan sürüm oluşturulmaz, APK artifact olarak indirilebilir.

Yerelde release anahtarıyla imzalamak için `~/.gradle/gradle.properties` dosyasına (repoya değil) şunları ekle:

```properties
kalkan.keystore.file=C:/Users/<kullanıcı>/kalkan-keystore/kalkan-release.jks
kalkan.keystore.password=...
kalkan.key.alias=kalkan
kalkan.key.password=...
```

`kalkan-release.jks` dosyasını ve şifresini kaybedersen kullanıcılar yeni sürümleri eskisinin üzerine kuramaz; güvenli bir yere yedekle.

## Lisans

GNU GPL v3.0 veya sonrası. Ayrıntılar: [LICENSE](LICENSE).
