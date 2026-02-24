package com.landc.note.data.sync

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.landc.note.data.model.CloudConfig
import com.landc.note.data.model.SyncStatus
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.datetime.Instant
import javax.inject.Inject
import javax.inject.Singleton

private val Context.dataStore: DataStore<Preferences> by preferencesDataStore(name = "sync_prefs")

@Singleton
class SyncPreferences @Inject constructor(
    @ApplicationContext private val context: Context
) {
    private object Keys {
        val LAST_SYNC_TIME = longPreferencesKey("last_sync_time")
        val CLOUD_ENDPOINT = stringPreferencesKey("cloud_endpoint")
        val CLOUD_BUCKET = stringPreferencesKey("cloud_bucket")
        val CLOUD_ACCESS_KEY = stringPreferencesKey("cloud_access_key")
        val CLOUD_SECRET_KEY = stringPreferencesKey("cloud_secret_key")
        val CLOUD_REGION = stringPreferencesKey("cloud_region")
        val CLOUD_USER_ID = stringPreferencesKey("cloud_user_id")
        val CLOUD_ENABLED = booleanPreferencesKey("cloud_enabled")
    }
    
    val syncStatus: Flow<SyncStatus> = context.dataStore.data.map { prefs ->
        SyncStatus(
            lastSyncTime = prefs[Keys.LAST_SYNC_TIME]?.let { 
                Instant.fromEpochMilliseconds(it) 
            }
        )
    }
    
    val cloudConfig: Flow<CloudConfig> = context.dataStore.data.map { prefs ->
        CloudConfig(
            endpoint = prefs[Keys.CLOUD_ENDPOINT] ?: "",
            bucketName = prefs[Keys.CLOUD_BUCKET] ?: "",
            accessKeyId = prefs[Keys.CLOUD_ACCESS_KEY] ?: "",
            accessKeySecret = prefs[Keys.CLOUD_SECRET_KEY] ?: "",
            region = prefs[Keys.CLOUD_REGION] ?: "",
            userId = prefs[Keys.CLOUD_USER_ID] ?: "",
            isEnabled = prefs[Keys.CLOUD_ENABLED] ?: false
        )
    }
    
    suspend fun updateLastSyncTime(time: Instant) {
        context.dataStore.edit { prefs ->
            prefs[Keys.LAST_SYNC_TIME] = time.toEpochMilliseconds()
        }
    }
    
    suspend fun updateCloudConfig(config: CloudConfig) {
        context.dataStore.edit { prefs ->
            prefs[Keys.CLOUD_ENDPOINT] = config.endpoint
            prefs[Keys.CLOUD_BUCKET] = config.bucketName
            prefs[Keys.CLOUD_ACCESS_KEY] = config.accessKeyId
            prefs[Keys.CLOUD_SECRET_KEY] = config.accessKeySecret
            prefs[Keys.CLOUD_REGION] = config.region
            prefs[Keys.CLOUD_USER_ID] = config.userId
            prefs[Keys.CLOUD_ENABLED] = config.isEnabled
        }
    }
}
