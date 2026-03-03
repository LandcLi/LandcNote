package forever.landc.note.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import forever.landc.note.R
import forever.landc.note.data.cloud.provider.CloudProviderType

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    viewModel: SettingsViewModel = hiltViewModel()
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    
    var showThemeDialog by remember { mutableStateOf(false) }
    
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.settings)) }
            )
        }
    ) { paddingValues ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(paddingValues)
                .verticalScroll(rememberScrollState())
        ) {
            SettingsSection(title = "提醒设置") {
                SettingsSwitch(
                    icon = Icons.Default.Notifications,
                    title = stringResource(R.string.reminder_enabled),
                    subtitle = "在任务截止时间发送提醒通知",
                    checked = uiState.reminderEnabled,
                    onCheckedChange = { viewModel.toggleReminder(it) }
                )
            }
            
            Divider(modifier = Modifier.padding(vertical = 8.dp))
            
            SettingsSection(title = "外观设置") {
                SettingsItem(
                    icon = Icons.Default.Palette,
                    title = stringResource(R.string.theme),
                    subtitle = when (uiState.themeMode) {
                        ThemeMode.LIGHT -> stringResource(R.string.theme_light)
                        ThemeMode.DARK -> stringResource(R.string.theme_dark)
                        ThemeMode.SYSTEM -> stringResource(R.string.theme_system)
                        else -> stringResource(R.string.theme_system)
                    },
                    onClick = { showThemeDialog = true }
                )
            }
            
            Divider(modifier = Modifier.padding(vertical = 8.dp))
            
            SettingsSection(title = "云同步") {
                SettingsSwitch(
                    icon = Icons.Default.Cloud,
                    title = "自动同步",
                    subtitle = "自动将数据同步到云端",
                    checked = uiState.autoSyncEnabled,
                    onCheckedChange = { viewModel.toggleAutoSync(it) }
                )
                
                SettingsItem(
                    icon = Icons.Default.Settings,
                    title = "云存储配置",
                    subtitle = when {
                        !uiState.cloudConfigured -> "点击配置云存储"
                        uiState.currentProviderType != null -> getProviderDisplayName(uiState.currentProviderType)
                        else -> "已配置"
                    },
                    onClick = { viewModel.showCloudConfigDialog() }
                )
                
                if (uiState.cloudConfigured) {
                    SettingsItem(
                        icon = Icons.Default.Sync,
                        title = "立即同步",
                        subtitle = uiState.lastSyncTime?.let { "上次同步: $it" } ?: "从未同步",
                        onClick = { viewModel.syncNow() },
                        trailing = {
                            when (uiState.syncStatus) {
                                SyncStatus.Syncing -> CircularProgressIndicator(
                                    modifier = Modifier.size(24.dp),
                                    strokeWidth = 2.dp
                                )
                                SyncStatus.Success -> Icon(
                                    Icons.Default.Check,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.primary
                                )
                                SyncStatus.Error -> Icon(
                                    Icons.Default.Error,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.error
                                )
                                SyncStatus.Idle -> {}
                            }
                        }
                    )
                }
            }
            
            Divider(modifier = Modifier.padding(vertical = 8.dp))
            
            SettingsSection(title = "数据管理") {
                SettingsItem(
                    icon = Icons.Default.CloudUpload,
                    title = "导出数据到本地",
                    subtitle = "将数据导出到本地存储",
                    onClick = { viewModel.exportData() }
                )
                
                SettingsItem(
                    icon = Icons.Default.CloudDownload,
                    title = "从本地导入数据",
                    subtitle = "从本地文件导入数据",
                    onClick = { viewModel.importData() }
                )
            }
            
            Divider(modifier = Modifier.padding(vertical = 8.dp))
            
            SettingsSection(title = stringResource(R.string.about)) {
                SettingsItem(
                    icon = Icons.Default.Info,
                    title = "版本",
                    subtitle = "1.0.0"
                )
                
                SettingsItem(
                    icon = Icons.Default.Code,
                    title = "开发者",
                    subtitle = "LandC"
                )
            }
        }
    }
    
    if (showThemeDialog) {
        ThemeSelectionDialog(
            currentMode = uiState.themeMode,
            onDismiss = { showThemeDialog = false },
            onSelect = { mode ->
                viewModel.setThemeMode(mode)
                showThemeDialog = false
            }
        )
    }
    
    if (uiState.showCloudConfigDialog) {
        CloudConfigDialog(
            onDismiss = { viewModel.hideCloudConfigDialog() },
            onSave = { providerType, endpoint, bucket, region, accessKey, secretKey ->
                viewModel.saveCloudConfig(
                    providerType = providerType,
                    endpoint = endpoint,
                    bucket = bucket,
                    region = region,
                    accessKey = accessKey,
                    secretKey = secretKey
                )
            }
        )
    }
}

@Composable
private fun SettingsSection(
    title: String,
    content: @Composable ColumnScope.() -> Unit
) {
    Column {
        Text(
            text = title,
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)
        )
        content()
    }
}

@Composable
private fun SettingsItem(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    subtitle: String,
    onClick: (() -> Unit)? = null,
    trailing: @Composable (() -> Unit)? = null
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(24.dp)
        )
        
        Spacer(modifier = Modifier.width(16.dp))
        
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
        
        trailing?.invoke()
    }
}

@Composable
private fun SettingsSwitch(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(24.dp)
        )
        
        Spacer(modifier = Modifier.width(16.dp))
        
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
        
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange
        )
    }
}

@Composable
private fun ThemeSelectionDialog(
    currentMode: ThemeMode,
    onDismiss: () -> Unit,
    onSelect: (ThemeMode) -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.theme)) },
        text = {
            Column {
                ThemeMode.entries.forEach { mode ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onSelect(mode) }
                            .padding(vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        RadioButton(
                            selected = mode == currentMode,
                            onClick = { onSelect(mode) }
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            text = when (mode) {
                                ThemeMode.LIGHT -> stringResource(R.string.theme_light)
                                ThemeMode.DARK -> stringResource(R.string.theme_dark)
                                ThemeMode.SYSTEM -> stringResource(R.string.theme_system)
                            }
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.confirm))
            }
        }
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CloudConfigDialog(
    onDismiss: () -> Unit,
    onSave: (CloudProviderType, String, String, String, String, String) -> Unit
) {
    var selectedProvider by remember { mutableStateOf(CloudProviderType.TENCENT_COS) }
    var endpoint by remember { mutableStateOf("") }
    var bucket by remember { mutableStateOf("") }
    var region by remember { mutableStateOf("") }
    var accessKey by remember { mutableStateOf("") }
    var secretKey by remember { mutableStateOf("") }
    var showSecretKey by remember { mutableStateOf(false) }
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("云存储配置") },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Text(
                    text = "选择云存储服务商",
                    style = MaterialTheme.typography.labelMedium
                )
                
                CloudProviderType.entries.filter { 
                    it == CloudProviderType.TENCENT_COS || it == CloudProviderType.ALIYUN_OSS 
                }.forEach { provider ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { selectedProvider = provider }
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        RadioButton(
                            selected = provider == selectedProvider,
                            onClick = { selectedProvider = provider }
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(getProviderDisplayName(provider))
                    }
                }
                
                Spacer(modifier = Modifier.height(8.dp))
                
                OutlinedTextField(
                    value = endpoint,
                    onValueChange = { endpoint = it },
                    label = { Text(getEndpointLabel(selectedProvider)) },
                    placeholder = { Text(getEndpointPlaceholder(selectedProvider)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                
                OutlinedTextField(
                    value = bucket,
                    onValueChange = { bucket = it },
                    label = { Text("存储桶名称 (Bucket)") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                
                OutlinedTextField(
                    value = region,
                    onValueChange = { region = it },
                    label = { Text(getRegionLabel(selectedProvider)) },
                    placeholder = { Text(getRegionPlaceholder(selectedProvider)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                
                OutlinedTextField(
                    value = accessKey,
                    onValueChange = { accessKey = it },
                    label = { Text("Access Key ID") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
                
                OutlinedTextField(
                    value = secretKey,
                    onValueChange = { secretKey = it },
                    label = { Text("Access Key Secret") },
                    singleLine = true,
                    visualTransformation = if (showSecretKey) VisualTransformation.None else PasswordVisualTransformation(),
                    trailingIcon = {
                        IconButton(onClick = { showSecretKey = !showSecretKey }) {
                            Icon(
                                imageVector = if (showSecretKey) Icons.Default.VisibilityOff else Icons.Default.Visibility,
                                contentDescription = if (showSecretKey) "隐藏密码" else "显示密码"
                            )
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onSave(selectedProvider, endpoint, bucket, region, accessKey, secretKey)
                },
                enabled = endpoint.isNotBlank() && bucket.isNotBlank() && 
                         accessKey.isNotBlank() && secretKey.isNotBlank()
            ) {
                Text("保存")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        }
    )
}

@Composable
private fun getProviderDisplayName(type: CloudProviderType?): String {
    return when (type) {
        CloudProviderType.TENCENT_COS -> "腾讯云 COS"
        CloudProviderType.ALIYUN_OSS -> "阿里云 OSS"
        CloudProviderType.AWS_S3 -> "AWS S3"
        CloudProviderType.CUSTOM -> "自定义"
        null -> "未配置"
    }
}

@Composable
private fun getEndpointLabel(type: CloudProviderType): String {
    return when (type) {
        CloudProviderType.TENCENT_COS -> "地域 (Region)"
        CloudProviderType.ALIYUN_OSS -> "Endpoint"
        else -> "Endpoint"
    }
}

@Composable
private fun getEndpointPlaceholder(type: CloudProviderType): String {
    return when (type) {
        CloudProviderType.TENCENT_COS -> "如: ap-guangzhou"
        CloudProviderType.ALIYUN_OSS -> "如: oss-cn-hangzhou.aliyuncs.com"
        else -> ""
    }
}

@Composable
private fun getRegionLabel(type: CloudProviderType): String {
    return when (type) {
        CloudProviderType.TENCENT_COS -> "地域简称"
        CloudProviderType.ALIYUN_OSS -> "地域 (Region)"
        else -> "Region"
    }
}

@Composable
private fun getRegionPlaceholder(type: CloudProviderType): String {
    return when (type) {
        CloudProviderType.TENCENT_COS -> "如: ap-guangzhou"
        CloudProviderType.ALIYUN_OSS -> "如: cn-hangzhou"
        else -> ""
    }
}
