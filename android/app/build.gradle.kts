plugins {
    id("com.android.application")
}

android {
    namespace = "io.github.loonykongux.streamtitle"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.loonykongux.streamtitle"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
    }

    // Публичный ключ для установки APK вручную (sideload). Он лежит в репозитории специально,
    // чтобы каждая сборка из GitHub Actions ставилась поверх предыдущей без удаления приложения.
    // Для публикации в Google Play нужен свой, секретный ключ.
    signingConfigs {
        create("sideload") {
            storeFile = file("signing/public-sideload.jks")
            storePassword = "stream-title-public"
            keyAlias = "sideload"
            keyPassword = "stream-title-public"
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("sideload")
        }
        debug {
            signingConfig = signingConfigs.getByName("sideload")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        buildConfig = true
    }

    lint {
        checkReleaseBuilds = false
        abortOnError = false
    }
}

dependencies {
    // Выравнивает версии kotlin-stdlib, которые тянут библиотеки AndroidX (иначе — дубли классов).
    implementation(platform("org.jetbrains.kotlin:kotlin-bom:1.8.22"))
    implementation("androidx.activity:activity:1.9.3")
    implementation("androidx.core:core:1.15.0")
    implementation("androidx.webkit:webkit:1.12.1")
}
