package forever.landc.note.data.cloud

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.*
import androidx.datastore.preferences.preferencesDataStore
import forever.landc.note.data.cloud.provider.CloudProviderType
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import javax.inject.Inject
import javax.inject.Singleton

private val Context.dataStore: DataStore<Preferences> by preferencesDataStore(name = "sync_preferences")

@Singleton
class SyncPreferences @Inject constructor(
    @ApplicationContext private val context: Context
) {
    private val dataStore = context.dataStore

    companion object {
        val CLOUD_PROVIDER_TYPE = stringPreferencesKey("cloud_provider_type")
        val CLOUD_ENDPOINT = stringPreferencesKey("cloud_endpoint")
        val CLOUD_BUCKET = stringPreferencesKey("cloud_bucket")
        val CLOUD_REGION = stringPreferencesKey("cloud_region")
        val CLOUD_ACCESS_KEY = stringPreferencesKey("cloud_access_key")
        val CLOUD_SECRET_KEY = stringPreferencesKey("cloud_secret_key")
        val LAST_SYNC_TIME = longPreferencesKey("last_sync_time")
        val LAST_SYNC_URL = stringPreferencesKey("last_sync_url")
        val AUTO_SYNC_ENABLED = booleanPreferencesKey("auto_sync_enabled")
        val SYNC_INTERVAL_HOURS = longPreferencesKey("sync_interval_hours")
    }

    suspend fun saveCloudConfig(
        endpoint: String,
        bucket: String,
        accessKey: String,
        secretKey: String,
        region: String = "",
        providerType: CloudProviderType = CloudProviderType.TENCENT_COS
    ) {
        dataStore.edit { preferences ->
            preferences[CLOUD_PROVIDER_TYPE] = providerType.name
            preferences[CLOUD_ENDPOINT] = endpoint
            preferences[CLOUD_BUCKET] = bucket
            preferences[CLOUD_REGION] = region
            preferences[CLOUD_ACCESS_KEY] = accessKey
            preferences[CLOUD_SECRET_KEY] = secretKey
        }
    }

    fun getCloudConfig(): Flow<StoredCloudConfig?> = dataStore.data.map { preferences ->
        val endpoint = preferences[CLOUD_ENDPOINT]
        val bucket = preferences[CLOUD_BUCKET]
        val accessKey = preferences[CLOUD_ACCESS_KEY]
        val secretKey = preferences[CLOUD_SECRET_KEY]
        val region = preferences[CLOUD_REGION] ?: ""
        val providerTypeName = preferences[CLOUD_PROVIDER_TYPE]

        if (endpoint != null && bucket != null && accessKey != null && secretKey != null) {
            val providerType = try {
                CloudProviderType.valueOf(providerTypeName ?: "TENCENT_COS")
            } catch (e: Exception) {
                CloudProviderType.TENCENT_COS
            }
            StoredCloudConfig(
                providerType = providerType,
                endpoint = endpoint,
                bucket = bucket,
                region = region,
                accessKey = accessKey,
                secretKey = secretKey
            )
        } else {
            null
        }
    }

    suspend fun saveLastSyncTime(time: Long) {
        dataStore.edit { preferences ->
            preferences[LAST_SYNC_TIME] = time
        }
    }

    fun getLastSyncTime(): Flow<Long> = dataStore.data.map { preferences ->
        preferences[LAST_SYNC_TIME] ?: 0L
    }

    suspend fun saveLastSyncUrl(url: String) {
        dataStore.edit { preferences ->
            preferences[LAST_SYNC_URL] = url
        }
    }

    fun getLastSyncUrl(): Flow<String?> = dataStore.data.map { preferences ->
        preferences[LAST_SYNC_URL]
    }

    suspend fun setAutoSyncEnabled(enabled: Boolean) {
        dataStore.edit { preferences ->
            preferences[AUTO_SYNC_ENABLED] = enabled
        }
    }

    fun isAutoSyncEnabled(): Flow<Boolean> = dataStore.data.map { preferences ->
        preferences[AUTO_SYNC_ENABLED] ?: false
    }

    suspend fun setSyncInterval(hours: Long) {
        dataStore.edit { preferences ->
            preferences[SYNC_INTERVAL_HOURS] = hours
        }
    }

    fun getSyncInterval(): Flow<Long> = dataStore.data.map { preferences ->
        preferences[SYNC_INTERVAL_HOURS] ?: 24L
    }

    suspend fun clear() {
        dataStore.edit { preferences ->
            preferences.clear()
        }
    }

    data class StoredCloudConfig(
        val providerType: CloudProviderType,
        val endpoint: String,
        val bucket: String,
        val region: String,
        val accessKey: String,
        val secretKey: String
    )
}
