# Kalkan DPI

[Türkçe](README.md) | **English**

An Android app that bypasses the blocks internet service providers enforce with DPI (deep packet inspection), directly on the phone and without root. The core that processes packets was written from scratch in Rust; it does not rely on external tools such as ciadpi, byedpi or zapret.

Website: https://kalkan.lynux.dev

## What it does

The app uses Android's VPN API to route traffic through its own TCP/IP stack on the phone. It finds the site name (SNI) in the TLS ClientHello or the HTTP `Host` header and, depending on the selected strategy, splits the packet, reorders it (disorder) or modifies the header. Traffic is not redirected to another server; connections go directly to the target site.

- **Automatic strategy finder:** Tests each of the 16 profiles in `strategies.json` (including Turkish carriers) one by one over a real connection, shows progress live and applies the fastest one with a single tap.
- **Network triggers:** Turns on when you switch to mobile data and off on the Wi-Fi networks you choose; can also start when the device boots.
- **Encrypted DNS (DoH):** Intercepts UDP/53 queries and resolves them through Cloudflare, Google, Quad9 or a custom DoH address. No need for Android's Private DNS setting. Includes IPv6 leak protection.
- **App filters:** "Communication and browsers" (detects Discord and installed browsers automatically), "All apps" or your own list.
- **Quick Settings tile:** Turn it on or off from the notification panel; shows the name of the active strategy.

## Installation

1. Download the latest `Kalkan-DPI-vX.Y.Z.apk` from the [Releases](../../releases/latest) page.
2. When Android asks, grant the "Install unknown apps" permission.
3. Open the app, accept the VPN request and connect.

Requires Android 8.0 (API 26) or higher. The APK is for phones with `arm64-v8a` and `armeabi-v7a` processors.

## Verifying the APK

Official releases are signed with a single key. The certificate fingerprint (SHA-256) of the APK you downloaded should be:

```
a0340bda39ccd74172e57f002520ff9ab72b4ce97459506e6d179f3e3b334122
```

If you want to build it yourself, the steps are in [docs/developer.md](docs/developer.md).

## License

GNU GPL v3.0 or later. Details: [LICENSE](LICENSE).
