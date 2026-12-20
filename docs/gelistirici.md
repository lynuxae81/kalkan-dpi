# Geliştirici notları

**Türkçe** | [English](developer.md)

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

Mimari ayrıntılar için [ARCHITECTURE.md](../ARCHITECTURE.md).

## Sürüm yayınlama

İmzalı APK'yı [GitHub Actions](../.github/workflows/release.yml) üretir.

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

