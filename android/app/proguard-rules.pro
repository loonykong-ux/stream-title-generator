# Методы моста AndroidBridge вызываются из JavaScript по имени — их нельзя переименовывать или удалять.
-keepattributes JavascriptInterface
-keepclassmembers class io.github.loonykongux.streamtitle.MainActivity$Bridge {
    @android.webkit.JavascriptInterface <methods>;
}
