package forever.landc.note.ui.todos

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import forever.landc.note.data.reminder.ReminderOption
import forever.landc.note.data.reminder.ReminderService
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toInstant
import kotlinx.datetime.toLocalDateTime

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReminderTimeSelector(
    reminderTime: Instant?,
    dueDate: Instant?,
    onReminderTimeChange: (Instant?) -> Unit,
    reminderService: ReminderService,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    val context = LocalContext.current
    var showTimePicker by remember { mutableStateOf(false) }
    var showPermissionDialog by remember { mutableStateOf(false) }
    
    val notificationPermissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission()
    ) { isGranted ->
        if (!isGranted) {
            showPermissionDialog = true
        }
    }
    
    val suggestedTimes = remember(reminderService, dueDate) {
        reminderService.getSuggestedReminderTimes(dueDate)
    }
    
    Column(modifier = modifier) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "提醒时间",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            
            if (reminderTime != null) {
                TextButton(
                    onClick = { onReminderTimeChange(null) },
                    enabled = enabled
                ) {
                    Text("清除", color = MaterialTheme.colorScheme.error)
                }
            }
        }
        
        Spacer(modifier = Modifier.height(8.dp))
        
        if (suggestedTimes.isNotEmpty()) {
            Text(
                text = "快速选择",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
            
            Spacer(modifier = Modifier.height(4.dp))
            
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                suggestedTimes.take(3).forEach { option ->
                    FilterChip(
                        selected = reminderTime == option.time,
                        onClick = {
                            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                if (!reminderService.hasNotificationPermission()) {
                                    notificationPermissionLauncher.launch(
                                        Manifest.permission.POST_NOTIFICATIONS
                                    )
                                } else {
                                    onReminderTimeChange(option.time)
                                }
                            } else {
                                onReminderTimeChange(option.time)
                            }
                        },
                        label = { Text(option.label) },
                        enabled = enabled
                    )
                }
            }
            
            Spacer(modifier = Modifier.height(8.dp))
        }
        
        OutlinedButton(
            onClick = { showTimePicker = true },
            modifier = Modifier.fillMaxWidth(),
            enabled = enabled
        ) {
            Icon(Icons.Default.Alarm, contentDescription = null)
            Spacer(modifier = Modifier.width(8.dp))
            Text(
                reminderTime?.let { formatReminderTime(it) } ?: "选择自定义时间"
            )
        }
        
        if (!reminderService.canScheduleExactAlarms() && reminderTime != null) {
            Spacer(modifier = Modifier.height(8.dp))
            
            Card(
                colors = CardDefaults.cardColors(
                    containerColor = MaterialTheme.colorScheme.errorContainer
                )
            ) {
                Row(
                    modifier = Modifier.padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        Icons.Default.Warning,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.error
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(
                        text = "需要精确闹钟权限才能准时提醒",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onErrorContainer
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    TextButton(onClick = {
                        val intent = Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM).apply {
                            data = Uri.parse("package:${context.packageName}")
                        }
                        context.startActivity(intent)
                    }) {
                        Text("设置")
                    }
                }
            }
        }
    }
    
    if (showTimePicker) {
        val datePickerState = rememberDatePickerState()
        val timePickerState = rememberTimePickerState()
        
        AlertDialog(
            onDismissRequest = { showTimePicker = false },
            title = { Text("选择提醒时间") },
            text = {
                Column {
                    DatePicker(state = datePickerState)
                    Spacer(modifier = Modifier.height(16.dp))
                    Text("时间", style = MaterialTheme.typography.labelMedium)
                    Spacer(modifier = Modifier.height(8.dp))
                    TimePicker(state = timePickerState)
                }
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        datePickerState.selectedDateMillis?.let { dateMillis ->
                            val localTime = kotlinx.datetime.LocalTime(
                                timePickerState.hour,
                                timePickerState.minute
                            )
                            val localDate = Instant.fromEpochMilliseconds(dateMillis)
                                .toLocalDateTime(TimeZone.currentSystemDefault())
                                .date
                            
                            val reminderInstant = kotlinx.datetime.LocalDateTime(localDate, localTime)
                                .toInstant(TimeZone.currentSystemDefault())
                            
                            onReminderTimeChange(reminderInstant)
                        }
                        showTimePicker = false
                    }
                ) {
                    Text("确定")
                }
            },
            dismissButton = {
                TextButton(onClick = { showTimePicker = false }) {
                    Text("取消")
                }
            }
        )
    }
    
    if (showPermissionDialog) {
        AlertDialog(
            onDismissRequest = { showPermissionDialog = false },
            title = { Text("需要通知权限") },
            text = { Text("为了发送任务提醒通知，需要您授权通知权限。") },
            confirmButton = {
                TextButton(onClick = {
                    val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                        data = Uri.parse("package:${context.packageName}")
                    }
                    context.startActivity(intent)
                    showPermissionDialog = false
                }) {
                    Text("去设置")
                }
            },
            dismissButton = {
                TextButton(onClick = { showPermissionDialog = false }) {
                    Text("取消")
                }
            }
        )
    }
}

private fun formatReminderTime(time: Instant): String {
    val local = time.toLocalDateTime(TimeZone.currentSystemDefault())
    return "${local.monthNumber}月${local.dayOfMonth}日 " +
           "${local.hour.toString().padStart(2, '0')}:" +
           "${local.minute.toString().padStart(2, '0')}"
}
