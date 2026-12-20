# JNI entry points are looked up by name from libkalkan.so.
-keep class io.kalkan.dpi.core.NativeCore { *; }
# VpnService.protect(int) is called reflectively from native code.
-keepclassmembers class * extends android.net.VpnService { public boolean protect(int); }
