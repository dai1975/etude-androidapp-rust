plugins {
    id("com.android.library")
    kotlin("android")
}

android {
    namespace = "com.example.method4"
    compileSdk = 34

    defaultConfig {
        minSdk = 29 // MediaProjection の Foreground Service 制限のため 29 以上を推奨
        targetSdk = 34
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.12.0")
    implementation("androidx.appcompat:appcompat:1.6.1")
    implementation("com.google.android.material:material:1.10.0")
    implementation("androidx.constraintlayout:constraintlayout:2.1.4")

    // MediaProjection 等の便利なライフサイクル管理用
    implementation("androidx.lifecycle:lifecycle-service:2.6.2")
}
