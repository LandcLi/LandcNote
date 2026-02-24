package com.landc.note.data.reminder

import android.Manifest
import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.landc.note.R
import com.landc.note.data.model.Task
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.datetime.Clock
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toInstant
import kotlinx.datetime.toJavaInstant
import kotlinx.datetime.toLocalDateTime
import java.time.ZoneId
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class ReminderService @Inject constructor(
    @ApplicationContext private val context: Context
) {
    companion object {
        const val CHANNEL_ID = "task_reminders"
        const val CHANNEL_NAME = "任务提醒"
        const val EXTRA_TASK_ID = "task_id"
        const val EXTRA_TASK_TITLE = "task_title"
        const val EXTRA_REMINDER_ID = "reminder_id"
    }
    
    private val alarmManager = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
    private val notificationManager = context.getSystemService(NotificationManager::class.java)
    
    fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                CHANNEL_NAME,
                NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "任务截止时间提醒"
                enableVibration(true)
                enableLights(true)
                setShowBadge(true)
            }
            
            notificationManager.createNotificationChannel(channel)
        }
    }
    
    fun hasNotificationPermission(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS
            ) == PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
    }
    
    fun canScheduleExactAlarms(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            alarmManager.canScheduleExactAlarms()
        } else {
            true
        }
    }
    
    fun scheduleReminder(
        taskId: String,
        taskTitle: String,
        reminderTime: Instant,
        reminderId: String = UUID.randomUUID().toString()
    ): String {
        val intent = Intent(context, ReminderReceiver::class.java).apply {
            putExtra(EXTRA_TASK_ID, taskId)
            putExtra(EXTRA_TASK_TITLE, taskTitle)
            putExtra(EXTRA_REMINDER_ID, reminderId)
        }
        
        val pendingIntent = PendingIntent.getBroadcast(
            context,
            reminderId.hashCode(),
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        
        val triggerTime = reminderTime.toJavaInstant()
            .atZone(ZoneId.systemDefault())
            .toEpochSecond() * 1000
        
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            if (alarmManager.canScheduleExactAlarms()) {
                alarmManager.setExactAndAllowWhileIdle(
                    AlarmManager.RTC_WAKEUP,
                    triggerTime,
                    pendingIntent
                )
            } else {
                alarmManager.setAndAllowWhileIdle(
                    AlarmManager.RTC_WAKEUP,
                    triggerTime,
                    pendingIntent
                )
            }
        } else {
            alarmManager.setExactAndAllowWhileIdle(
                AlarmManager.RTC_WAKEUP,
                triggerTime,
                pendingIntent
            )
        }
        
        return reminderId
    }
    
    fun scheduleTaskReminder(task: Task): String? {
        val reminderTime = task.reminderTime ?: return null
        return scheduleReminder(
            taskId = task.id,
            taskTitle = task.title,
            reminderTime = reminderTime
        )
    }
    
    fun cancelReminder(reminderId: String) {
        val intent = Intent(context, ReminderReceiver::class.java)
        val pendingIntent = PendingIntent.getBroadcast(
            context,
            reminderId.hashCode(),
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        alarmManager.cancel(pendingIntent)
    }
    
    fun cancelTaskReminders(taskId: String) {
        // 取消所有与该任务相关的提醒
        // 在实际应用中，需要追踪所有提醒ID
    }
    
    fun showNotification(
        taskId: String,
        taskTitle: String,
        reminderId: String
    ) {
        val notification = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("任务提醒")
            .setContentText(taskTitle)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_REMINDER)
            .build()
        
        notificationManager.notify(reminderId.hashCode(), notification)
    }
    
    fun getSuggestedReminderTimes(dueDate: Instant?): List<ReminderOption> {
        if (dueDate == null) return emptyList()
        
        val now = Clock.System.now()
        val dueLocal = dueDate.toLocalDateTime(TimeZone.currentSystemDefault())
        
        return buildList {
            if (dueDate > now) {
                val minutesBefore = listOf(15, 30, 60, 120, 1440)
                
                minutesBefore.forEach { minutes ->
                    val reminderTime = dueDate.minus(
                        kotlinx.datetime.DateTimePeriod(minutes = minutes),
                        TimeZone.currentSystemDefault()
                    )
                    
                    if (reminderTime > now) {
                        add(
                            ReminderOption(
                                time = reminderTime,
                                label = when (minutes) {
                                    15 -> "提前15分钟"
                                    30 -> "提前30分钟"
                                    60 -> "提前1小时"
                                    120 -> "提前2小时"
                                    1440 -> "提前1天"
                                    else -> "提前${minutes}分钟"
                                }
                            )
                        )
                    }
                }
            }
        }
    }
}

data class ReminderOption(
    val time: Instant,
    val label: String
)

data class ReminderInfo(
    val id: String,
    val taskId: String,
    val time: Instant,
    val isEnabled: Boolean = true
)
