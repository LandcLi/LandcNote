package forever.landc.note.ui.settings

import android.content.Context
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.cloud.CloudStorageService
import forever.landc.note.data.cloud.SyncManager
import forever.landc.note.data.cloud.SyncPreferences
import forever.landc.note.data.cloud.provider.CloudConfig
import forever.landc.note.data.cloud.provider.CloudProviderType
import forever.landc.note.data.repository.NoteRepository
import forever.landc.note.data.repository.TodoRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import javax.inject.Inject

data class SettingsUiState(
    val reminderEnabled: Boolean = true,
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    val autoSyncEnabled: Boolean = false,
    val cloudConfigured: Boolean = false,
    val currentProviderType: CloudProviderType? = null,
    val lastSyncTime: String? = null,
    val showCloudConfigDialog: Boolean = false,
    val syncStatus: SyncStatus = SyncStatus.Idle
)

enum class ThemeMode {
    LIGHT,
    DARK,
    SYSTEM
}

enum class SyncStatus {
    Idle,
    Syncing,
    Success,
    Error
}

@HiltViewModel
class SettingsViewModel @Inject constructor(
    @ApplicationContext private val context: Context,
    private val noteRepository: NoteRepository,
    private val todoRepository: TodoRepository,
    private val cloudStorage: CloudStorageService,
    private val syncManager: SyncManager,
    private val syncPreferences: SyncPreferences
) : ViewModel() {

    private val _uiState = MutableStateFlow(SettingsUiState())
    val uiState: StateFlow<SettingsUiState> = _uiState.asStateFlow()

    init {
        loadSettings()
    }

    private fun loadSettings() {
        viewModelScope.launch {
            syncPreferences.isAutoSyncEnabled().collect { enabled ->
                _uiState.update { it.copy(autoSyncEnabled = enabled) }
            }
        }

        viewModelScope.launch {
            syncPreferences.getCloudConfig().collect { config ->
                _uiState.update { it.copy(cloudConfigured = config != null) }
                config?.let {
                    val cloudConfig = CloudConfig(
                        providerType = it.providerType,
                        endpoint = it.endpoint,
                        bucketName = it.bucket,
                        region = it.region,
                        accessKeyId = it.accessKey,
                        accessKeySecret = it.secretKey
                    )
                    cloudStorage.initialize(cloudConfig)
                    _uiState.update { state -> 
                        state.copy(currentProviderType = cloudStorage.getCurrentProviderType())
                    }
                }
            }
        }

        viewModelScope.launch {
            syncPreferences.getLastSyncTime().collect { time ->
                if (time > 0) {
                    val date = Date(time)
                    val formatter = SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.getDefault())
                    _uiState.update { it.copy(lastSyncTime = formatter.format(date)) }
                }
            }
        }
    }

    fun toggleReminder(enabled: Boolean) {
        _uiState.update { it.copy(reminderEnabled = enabled) }
    }

    fun setThemeMode(mode: ThemeMode) {
        _uiState.update { it.copy(themeMode = mode) }
    }

    fun toggleAutoSync(enabled: Boolean) {
        viewModelScope.launch {
            syncPreferences.setAutoSyncEnabled(enabled)
            if (enabled) {
                syncManager.schedulePeriodicSync()
            } else {
                syncManager.cancelPeriodicSync()
            }
        }
    }

    fun showCloudConfigDialog() {
        _uiState.update { it.copy(showCloudConfigDialog = true) }
    }

    fun hideCloudConfigDialog() {
        _uiState.update { it.copy(showCloudConfigDialog = false) }
    }

    fun saveCloudConfig(
        providerType: CloudProviderType,
        endpoint: String,
        bucket: String,
        region: String,
        accessKey: String,
        secretKey: String
    ) {
        viewModelScope.launch {
            syncPreferences.saveCloudConfig(
                endpoint = endpoint,
                bucket = bucket,
                accessKey = accessKey,
                secretKey = secretKey,
                region = region,
                providerType = providerType
            )
            
            val cloudConfig = CloudConfig(
                providerType = providerType,
                endpoint = endpoint,
                bucketName = bucket,
                region = region,
                accessKeyId = accessKey,
                accessKeySecret = secretKey
            )
            
            val result = cloudStorage.initialize(cloudConfig)
            result.onSuccess {
                _uiState.update { 
                    it.copy(
                        cloudConfigured = true, 
                        showCloudConfigDialog = false,
                        currentProviderType = providerType
                    )
                }
            }.onFailure {
                _uiState.update { it.copy(cloudConfigured = false) }
            }
        }
    }

    fun syncNow() {
        viewModelScope.launch {
            _uiState.update { it.copy(syncStatus = SyncStatus.Syncing) }
            val result = syncManager.performFullSync()
            result.onSuccess {
                _uiState.update { it.copy(syncStatus = SyncStatus.Success) }
            }.onFailure {
                _uiState.update { it.copy(syncStatus = SyncStatus.Error) }
            }
        }
    }

    fun exportData() {
        viewModelScope.launch {
            // TODO: 实现数据导出功能
        }
    }

    fun importData() {
        viewModelScope.launch {
            // TODO: 实现数据导入功能
        }
    }
}
