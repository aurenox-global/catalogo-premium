# Mantener BouncyCastle (Ed25519)
-keep class org.bouncycastle.** { *; }
-dontwarn org.bouncycastle.**
# Compose ya trae sus reglas

# Dependencias opcionales de Tink / anotaciones
-dontwarn com.google.errorprone.annotations.**
-dontwarn javax.annotation.**
-dontwarn com.google.crypto.tink.**
-keep class com.google.crypto.tink.** { *; }

