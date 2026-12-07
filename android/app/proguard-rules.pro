# Keep UniFFI JNA & native WebRTC bindings intact
-keep class uniffi.hermit_core.** { *; }
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.Structure { *; }
-keep class org.webrtc.** { *; }
