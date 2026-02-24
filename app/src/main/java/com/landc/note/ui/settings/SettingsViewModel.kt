package com.landc.note.ui.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.landc.note.data.model.CloudConfig
import com.landc.note.data.model.SyncStatus
import com.landc.note.data.sync.SyncEngine
import com.landc.note.data.sync.SyncPreferences
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

data class SettingsUiState(
    val cloudConfig: CloudConfig = CloudConfig(),
    val syncStatus: SyncStatus = SyncStatus(),
    val reminderEnabled: Boolean = true,
    val themeMode: ThemeMode = ThemeMode.SYSTEM
)

enum class ThemeMode {
    LIGHT,
    DARK,
    SYSTEM
}

@HiltViewModel
class SettingsViewModel @Inject constructor(
    private val syncPreferences: SyncPreferences,
    private val syncEngine: SyncEngine
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(SettingsUiState())
    val uiState: StateFlow<SettingsUiState> = _uiState.asStateFlow()
    
    init {
        loadSettings()
    }
    
    private fun loadSettings() {
        viewModelScope.launch {
            combine(
                syncPreferences.cloudConfig,
                syncEngine.syncStatus
            ) { config, status ->
                SettingsUiState(
                    cloudConfig = config,
                    syncStatus = status
                )
            }.collect { state ->
                _uiState.update { state }
            }
        }
    }
    
    fun updateCloudConfig(config: CloudConfig) {
        viewModelScope.launch {
            syncPreferences.updateCloudConfig(config)
        }
    }
    
    fun toggleReminder(enabled: Boolean) {
        _uiState.update { it.copy(reminderEnabled = enabled) }
    }
    
    fun setThemeMode(mode: ThemeMode) {
        _uiState.update { it.copy(themeMode = mode) }
    }
    
    fun performSync() {
        viewModelScope.launch {
            syncEngine.performFullSync()
        }
    }
}
