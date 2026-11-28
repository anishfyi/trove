# Trove Android ProGuard / R8 Rules

# Keep JNI native bridge entry points & signatures intact for libtrove_ffi.so
-keep class co.velofy.trove.data.TroveNativeBridge {
    native <methods>;
    public static boolean isNativeLoaded();
}
-keepclasseswithmembernames,includedescriptorclasses class co.velofy.trove.data.TroveNativeBridge {
    native <methods>;
}

# Keep Kotlinx Serialization generated serializers & companion objects
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class co.velofy.trove.data.**$$serializer { *; }
-keepclassmembers class co.velofy.trove.data.** {
    *** Companion;
}
-keepclasseswithmembers class co.velofy.trove.data.** {
    kotlinx.serialization.KSerializer serializer(...);
}

# OkHttp & Okio
-dontwarn okhttp3.**
-dontwarn okio.**
-dontwarn javax.annotation.**
-dontwarn org.conscrypt.**
-dontwarn org.bouncycastle.**
-dontwarn org.openjsse.**

# Retain line numbers for crisp crash traces
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile
