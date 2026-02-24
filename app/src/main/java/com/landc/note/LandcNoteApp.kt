package com.landc.note

import android.app.Application
import dagger.hilt.android.HiltAndroidApp

@HiltAndroidApp
class LandcNoteApp : Application() {
    override fun onCreate() {
        super.onCreate()
    }
}
