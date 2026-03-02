package forever.landc.note.ui.todos

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import forever.landc.note.data.model.RepeatConfig
import forever.landc.note.data.model.RepeatType
import kotlinx.datetime.DayOfWeek

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RepeatConfigSelector(
    repeatConfig: RepeatConfig,
    onConfigChange: (RepeatConfig) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    var showCustomDialog by remember { mutableStateOf(false) }
    
    Column(modifier = modifier) {
        Text(
            text = "重复",
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        
        Spacer(modifier = Modifier.height(8.dp))
        
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            RepeatType.entries.filter { it != RepeatType.CUSTOM }.forEach { type ->
                FilterChip(
                    selected = repeatConfig.type == type,
                    onClick = { 
                        onConfigChange(RepeatConfig(type = type))
                    },
                    label = { 
                        Text(
                            when (type) {
                                RepeatType.NONE -> "不重复"
                                RepeatType.DAILY -> "每天"
                                RepeatType.WEEKLY -> "每周"
                                RepeatType.MONTHLY -> "每月"
                                RepeatType.YEARLY -> "每年"
                                RepeatType.CUSTOM -> "自定义"
                            }
                        ) 
                    },
                    enabled = enabled
                )
            }
            
            FilterChip(
                selected = repeatConfig.type == RepeatType.CUSTOM,
                onClick = { showCustomDialog = true },
                label = { Text("自定义") },
                enabled = enabled
            )
        }
        
        if (repeatConfig.type != RepeatType.NONE) {
            Spacer(modifier = Modifier.height(8.dp))
            
            Text(
                text = getRepeatDescription(repeatConfig),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
    }
    
    if (showCustomDialog) {
        CustomRepeatDialog(
            initialConfig = repeatConfig,
            onDismiss = { showCustomDialog = false },
            onConfirm = { config ->
                onConfigChange(config)
                showCustomDialog = false
            }
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CustomRepeatDialog(
    initialConfig: RepeatConfig,
    onDismiss: () -> Unit,
    onConfirm: (RepeatConfig) -> Unit
) {
    var repeatType by remember { mutableStateOf(initialConfig.type) }
    var interval by remember { mutableIntStateOf(initialConfig.interval) }
    var selectedDays by remember { mutableStateOf(initialConfig.daysOfWeek.toSet()) }
    
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("自定义重复") },
        text = {
            Column {
                Text("重复周期", style = MaterialTheme.typography.labelMedium)
                Spacer(modifier = Modifier.height(8.dp))
                
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    listOf(
                        RepeatType.DAILY to "天",
                        RepeatType.WEEKLY to "周",
                        RepeatType.MONTHLY to "月"
                    ).forEach { (type, label) ->
                        FilterChip(
                            selected = repeatType == type,
                            onClick = { repeatType = type },
                            label = { Text(label) }
                        )
                    }
                }
                
                Spacer(modifier = Modifier.height(16.dp))
                
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Text("每", style = MaterialTheme.typography.bodyMedium)

                    OutlinedTextField(
                        value = interval.toString(),
                        onValueChange = {
                            interval = it.toIntOrNull() ?: 1
                        },
                        modifier = Modifier.width(80.dp),
                        singleLine = true
                    )

                    Text(
                        when (repeatType) {
                            RepeatType.DAILY -> "天"
                            RepeatType.WEEKLY -> "周"
                            RepeatType.MONTHLY -> "月"
                            else -> ""
                        },
                        style = MaterialTheme.typography.bodyMedium
                    )
                }
                
                if (repeatType == RepeatType.WEEKLY) {
                    Spacer(modifier = Modifier.height(16.dp))
                    
                    Text("重复日期", style = MaterialTheme.typography.labelMedium)
                    Spacer(modifier = Modifier.height(8.dp))
                    
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        DayOfWeek.entries.forEach { day ->
                            val dayNames = listOf("日", "一", "二", "三", "四", "五", "六")
                            FilterChip(
                                selected = day.ordinal in selectedDays,
                                onClick = {
                                    selectedDays = if (day.ordinal in selectedDays) {
                                        selectedDays - day.ordinal
                                    } else {
                                        selectedDays + day.ordinal
                                    }
                                },
                                label = { Text(dayNames[day.ordinal]) },
                                modifier = Modifier.size(40.dp)
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                onConfirm(
                    RepeatConfig(
                        type = repeatType,
                        interval = interval,
                        daysOfWeek = selectedDays.toList()
                    )
                )
            }) {
                Text("确定")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        }
    )
}

private fun getRepeatDescription(config: RepeatConfig): String {
    return when (config.type) {
        RepeatType.NONE -> ""
        RepeatType.DAILY -> if (config.interval == 1) "每天重复" else "每${config.interval}天重复"
        RepeatType.WEEKLY -> {
            if (config.daysOfWeek.isNotEmpty()) {
                val dayNames = listOf("周日", "周一", "周二", "周三", "周四", "周五", "周六")
                val days = config.daysOfWeek.sorted().map { dayNames[it] }.joinToString(", ")
                "每周 $days 重复"
            } else {
                if (config.interval == 1) "每周重复" else "每${config.interval}周重复"
            }
        }
        RepeatType.MONTHLY -> if (config.interval == 1) "每月重复" else "每${config.interval}月重复"
        RepeatType.YEARLY -> if (config.interval == 1) "每年重复" else "每${config.interval}年重复"
        RepeatType.CUSTOM -> "自定义重复"
    }
}
