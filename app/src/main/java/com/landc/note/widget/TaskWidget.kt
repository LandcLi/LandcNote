package com.landc.note.widget

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.*
import androidx.glance.action.ActionParameters
import androidx.glance.action.clickable
import androidx.glance.appwidget.*
import androidx.glance.appwidget.action.ActionCallback
import androidx.glance.appwidget.action.actionRunCallback
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.layout.*
import androidx.glance.text.*
import com.landc.note.MainActivity
import com.landc.note.R
import kotlinx.datetime.Instant
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

class TaskWidget : GlanceAppWidget() {
    
    override val minResizeWidth: DpSize = DpSize(180.dp, 100.dp)
    override val minResizeHeight: DpSize = DpSize(180.dp, 100.dp)
    
    override suspend fun provideGlance(context: Context, id: GlanceAppWidgetId) {
        val taskCount = WidgetDataProvider.getTodayTaskCount(context)
        val tasks = WidgetDataProvider.getTodayTasks(context)
        
        provideContent {
            TaskWidgetContent(
                taskCount = taskCount,
                tasks = tasks
            )
        }
    }
}

@Composable
private fun TaskWidgetContent(
    taskCount: Int,
    tasks: List<WidgetTask>
) {
    Column(
        modifier = GlanceModifier
            .fillMaxSize()
            .background(Color.White)
            .padding(16.dp),
        verticalAlignment = Alignment.Top,
        horizontalAlignment = Alignment.Start
    ) {
        Row(
            modifier = GlanceModifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Text(
                text = "今日待办",
                style = TextStyle(
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                    color = Color(0xFF1565C0)
                )
            )
            
            Spacer(modifier = GlanceModifier.defaultWeight())
            
            Text(
                text = "$taskCount",
                style = TextStyle(
                    fontSize = 14.sp,
                    color = Color(0xFF666666)
                )
            )
        }
        
        Spacer(modifier = GlanceModifier.height(12.dp))
        
        if (tasks.isEmpty()) {
            Text(
                text = "暂无待办任务",
                style = TextStyle(
                    fontSize = 14.sp,
                    color = Color(0xFF999999)
                )
            )
        } else {
            tasks.take(5).forEach { task ->
                TaskWidgetItem(task = task)
                Spacer(modifier = GlanceModifier.height(8.dp))
            }
        }
    }
}

@Composable
private fun TaskWidgetItem(task: WidgetTask) {
    Row(
        modifier = GlanceModifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = if (task.isCompleted) "✓" else "○",
            style = TextStyle(
                fontSize = 14.sp,
                color = if (task.isCompleted) Color(0xFF4CAF50) else Color(0xFF999999)
            )
        )
        
        Spacer(modifier = GlanceModifier.width(8.dp))
        
        Column {
            Text(
                text = task.title,
                style = TextStyle(
                    fontSize = 14.sp,
                    color = if (task.isCompleted) Color(0xFF999999) else Color(0xFF333333),
                    textDecoration = if (task.isCompleted) TextDecoration.LineThrough else null
                ),
                maxLines = 1
            )
            
            task.dueTime?.let { time ->
                Text(
                    text = time,
                    style = TextStyle(
                        fontSize = 12.sp,
                        color = Color(0xFF999999)
                    )
                )
            }
        }
    }
}

data class WidgetTask(
    val id: String,
    val title: String,
    val isCompleted: Boolean,
    val dueTime: String? = null
)

object WidgetDataProvider {
    suspend fun getTodayTaskCount(context: Context): Int {
        // TODO: 从数据库获取今日任务数量
        return 0
    }
    
    suspend fun getTodayTasks(context: Context): List<WidgetTask> {
        // TODO: 从数据库获取今日任务列表
        return emptyList()
    }
}

class TaskWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = TaskWidget()
}

class ToggleTaskAction : ActionCallback {
    override suspend fun onAction(
        context: Context,
        glanceId: GlanceId,
        parameters: ActionParameters
    ) {
        val taskId = parameters[ActionParameters.Key<String>("taskId")]
        // TODO: 切换任务完成状态
    }
}
