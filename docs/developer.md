# Developer notes

[Türkçe](gelistirici.md) | **English**

## Building

Requirements: JDK 17, Android SDK, NDK `25.1.8937393`, Rust (stable) and [cargo-ndk](https://github.com/bbqsrc/cargo-ndk).

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk

# Rust tests
cd rust && cargo test --workspace && cd ..

# APK (Gradle builds the Rust core itself with cargo-ndk)
cd android && ./gradlew assembleFossRelease
```

The APK is written to `android/app/build/outputs/apk/foss/release/`. To skip the Rust step and use the prebuilt `.so` files, add `-Pkalkan.skipRust=true`.

There are two flavors:

| | `foss` | `play` |
|---|---|---|
| Closed-source dependencies | none | Google Play Billing only |
| Strategy finder and network triggers | included | Pro |

For architecture details, see [ARCHITECTURE.md](../ARCHITECTURE.md).

## Publishing a release

[GitHub Actions](../.github/workflows/release.yml) builds the signed APK.

1. Create the key once: `powershell -ExecutionPolicy Bypass -File scripts\keystore-olustur.ps1`
2. Under Repo > Settings > Secrets and variables > Actions, add `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS` and `KEY_PASSWORD`.
3. Increase `versionCode` and `versionName` in `android/app/build.gradle.kts`.
4. Tag and push:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```

If you run the "Release APK" workflow manually from the Actions tab, no release is created; the APK can be downloaded as an artifact instead.

To sign with the release key locally, add the following to `~/.gradle/gradle.properties` (not to the repository):

```properties
kalkan.keystore.file=C:/Users/<user>/kalkan-keystore/kalkan-release.jks
kalkan.keystore.password=...
kalkan.key.alias=kalkan
kalkan.key.password=...
```

If you lose `kalkan-release.jks` or its password, users won't be able to install new versions over the old one; keep a backup in a safe place.
