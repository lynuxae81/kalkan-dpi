# Kalkan DPI — Mimari ve Faz Planı

Harici DPI aracı (ciadpi, byedpi, zapret …) kullanmadan, kendi Rust çekirdeğiyle çalışan yerel
(root gerektirmeyen) Android DPI atlatma uygulaması. Hedef test cihazı: **Samsung Galaxy A25 5G**
(Exynos 1280, `arm64-v8a`, Android 14/15 – One UI 6/7).

## 1. Depo düzeni

```
rust/                         Cargo workspace
  dpi-core/                   Platformdan bağımsız çekirdek (Android + ileride iOS XCFramework)
    src/config.rs             EngineConfig, Strategy, PosSpec (JSON ↔ serde)
    src/tls.rs                TLS ClientHello / SNI ayrıştırıcı, TLS kayıt bölme (tlsrec)
    src/http.rs               HTTP istek tespiti, Host başlığı manipülasyonları
    src/desync.rs             split / disorder (düşük TTL) / oob / disoob gönderim motoru
    src/dns.rs                Minimal DNS mesaj ayrıştırma/oluşturma (soru, TTL, NODATA, SERVFAIL)
    src/doh.rs                Saf Rust DoH istemcisi (rustls + HTTP/1.1 keep-alive havuzu)
    src/resolver.rs           DNS önbelleği + IPv6 (AAAA) engelleme + DoH yönlendirme
    src/net.rs                SocketProtector (VpnService.protect) + korumalı TCP/UDP soketleri
    src/device.rs             (unix) TUN fd → AsyncRead/AsyncWrite
    src/engine.rs             ipstack kullanıcı-alanı TCP/IP yığını: TCP oturum yönlendirici,
                              UDP röle, DNS yakalama (UDP/53), QUIC engelleme, IPv6 politikası
    src/probe.rs              Strateji test motoru (DoH çözümleme + desync'li TLS el sıkışma + gecikme)
    src/stats.rs              Atomik sayaçlar
  dpi-android-jni/            `libkalkan.so` — JNI köprüsü (jni 0.21), VpnService.protect geri çağrısı

android/                      Gradle projesi (AGP 8.5.2, Kotlin 2.0.21, Compose BOM 2024.09)
  core/native/                Android kütüphanesi: NativeCore (external fun) + jniLibs; cargo-ndk görevi
  app/
    src/main/                 Ortak kod (Clean Architecture + MVVM)
      domain/                 Modeller, repository arayüzleri, FeatureEntitlementProvider
      data/                   DataStore ayarları, strategies.json deposu, uygulama tarayıcı
      service/                KalkanVpnService, NetworkRules (NetworkCallback), BootReceiver, TileService
      ui/                     Compose: Bağlantı · Stratejiler · Otomasyon · Ayarlar
      assets/strategies.json  Rust motorunun parametreleriyle profiller (TR operatörleri + genel)
    src/foss/                 FossEntitlementProvider (her şey açık) + Bağış ekranı
    src/play/                 PlayEntitlementProvider (Google Play Billing, yalnızca playImplementation)
```

## 2. Veri yolu

```
Uygulama ──► TUN (VpnService) ──► dpi-core / ipstack
   TCP  : ipstack akışı ─► ilk yük okunur (tam TLS kaydı / HTTP başlığı)
          ─► SNI/Host bulunur ─► strateji uygulanır (tlsrec, Host hileleri, split/disorder/oob)
          ─► korumalı soketle hedefe ─► çift yönlü kopya
   UDP/53: DNS sorgusu ─► önbellek ─► DoH (Cloudflare/Google/Quad9/özel) ─► yanıt
   UDP/443 (QUIC): isteğe bağlı engellenir → tarayıcı TCP/TLS'e düşer (desync uygulanabilir)
   Diğer UDP: korumalı UDP soketiyle röle
   IPv6 : ::/0 TUN'a yönlenir (sızıntı yok); "IPv6 engelle" açıksa v6 akışları RST + AAAA→NODATA
```

Uygulamanın kendi paketi her zaman VPN dışında tutulur (allowed/disallowed listesi) ve ek
güvenlik olarak çekirdeğin açtığı her soket `VpnService.protect(fd)` ile korunur.

## 3. Flavor izolasyonu

| | `foss` | `play` |
|---|---|---|
| Kapalı kaynak bağımlılık | yok | `com.android.billingclient` (yalnızca `playImplementation`) |
| Pro özellikler | hepsi açık | `FeatureEntitlementProvider` ile kilitli |
| Ek ekran | Destek Ol / Bağış | Pro'ya yükselt |

## 4. Fazlar ve doğrulama kapıları

| Faz | İçerik | Kapı |
|---|---|---|
| 1 | dpi-core (SNI, split/disorder, DoH) + JNI | `cargo test`, `cargo ndk -t arm64-v8a -t armeabi-v7a build --release` |
| 2 | Android iskelet, flavor'lar, VpnService, tunFd → Rust, Bağlan/Kes | `gradlew assembleFossDebug assemblePlayDebug` |
| 3 | DoH ayarları, uygulama filtreleri, Hızlı Karo | aynı |
| 4 | Strateji bulucu, ağ tetikleyicileri, UI cilası | temiz derleme + `foss` bağımlılık ağacı denetimi |
