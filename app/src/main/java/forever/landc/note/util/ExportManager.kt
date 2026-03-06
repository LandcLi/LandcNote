package forever.landc.note.util

import android.content.Context
import android.content.Intent
import android.os.Environment
import androidx.core.content.FileProvider
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import com.squareup.moshi.Moshi
import com.squareup.moshi.kotlin.reflect.KotlinJsonAdapterFactory
import kotlinx.datetime.Clock
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime
import java.io.File
import java.io.FileWriter
import java.text.SimpleDateFormat
import java.util.*

object ExportManager {
    
    private val moshi = Moshi.Builder()
        .addLast(KotlinJsonAdapterFactory())
        .build()
    
    private val dateFormat = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.getDefault())
    
    fun exportDocumentToMarkdown(document: Document): String {
        val sb = StringBuilder()
        
        sb.appendLine("---")
        sb.appendLine("title: ${document.title}")
        sb.appendLine("created: ${formatInstant(document.createdAt)}")
        sb.appendLine("updated: ${formatInstant(document.updatedAt)}")
        sb.appendLine("favorite: ${document.isFavorite}")
        sb.appendLine("---")
        sb.appendLine()
        sb.appendLine(document.content)
        
        return sb.toString()
    }
    
    fun exportDocumentsToMarkdown(documents: List<Document>): String {
        val sb = StringBuilder()
        
        documents.forEachIndexed { index, doc ->
            if (index > 0) {
                sb.appendLine()
                sb.appendLine("---")
                sb.appendLine()
            }
            sb.append(exportDocumentToMarkdown(doc))
        }
        
        return sb.toString()
    }
    
    fun exportTasksToText(tasks: List<Task>, taskLists: List<TaskList>): String {
        val sb = StringBuilder()
        
        sb.appendLine("# 任务列表导出")
        sb.appendLine("导出时间: ${formatInstant(Clock.System.now())}")
        sb.appendLine()
        
        val groupedByList = tasks.groupBy { it.listId }
        
        groupedByList.forEach { (listId, listTasks) ->
            val listName = taskLists.find { it.id == listId }?.name ?: "未知列表"
            sb.appendLine("## $listName")
            sb.appendLine()
            
            listTasks.forEach { task ->
                val status = if (task.isCompleted) "[x]" else "[ ]"
                val priority = when (task.toPriorityEnum()) {
                    forever.landc.note.data.model.Priority.HIGH -> " [高]"
                    forever.landc.note.data.model.Priority.MEDIUM -> " [中]"
                    forever.landc.note.data.model.Priority.LOW -> " [低]"
                    else -> ""
                }
                val dueDate = task.dueDate?.let { 
                    " (截止: ${formatInstant(it)})" 
                } ?: ""
                
                sb.appendLine("- $status ${task.title}$priority$dueDate")
                if (task.description.isNotBlank()) {
                    sb.appendLine("  ${task.description}")
                }
            }
            sb.appendLine()
        }
        
        return sb.toString()
    }
    
    fun exportToJson(
        notebooks: List<Notebook>,
        documents: List<Document>,
        taskLists: List<TaskList>,
        tasks: List<Task>
    ): String {
        val data = mapOf(
            "exportTime" to Clock.System.now().toEpochMilliseconds(),
            "version" to 2,
            "notebooks" to notebooks.map { nb ->
                mapOf(
                    "id" to nb.id,
                    "name" to nb.name,
                    "createdAt" to nb.createdAt.toEpochMilliseconds(),
                    "updatedAt" to nb.updatedAt.toEpochMilliseconds(),
                    "color" to nb.color,
                    "sortOrder" to nb.sortOrder,
                    "parentId" to nb.parentId,
                    "isExpanded" to nb.isExpanded
                )
            },
            "documents" to documents.map { doc ->
                mapOf(
                    "id" to doc.id,
                    "notebookId" to doc.notebookId,
                    "title" to doc.title,
                    "content" to doc.content,
                    "createdAt" to doc.createdAt.toEpochMilliseconds(),
                    "updatedAt" to doc.updatedAt.toEpochMilliseconds(),
                    "isFavorite" to doc.isFavorite,
                    "folderId" to doc.folderId
                )
            },
            "taskLists" to taskLists,
            "tasks" to tasks.map { task ->
                mapOf(
                    "id" to task.id,
                    "listId" to task.listId,
                    "title" to task.title,
                    "description" to task.description,
                    "dueDate" to task.dueDate?.toEpochMilliseconds(),
                    "reminderTime" to task.reminderTime?.toEpochMilliseconds(),
                    "priority" to task.priority,
                    "isCompleted" to task.isCompleted,
                    "completedAt" to task.completedAt?.toEpochMilliseconds(),
                    "createdAt" to task.createdAt.toEpochMilliseconds(),
                    "updatedAt" to task.updatedAt.toEpochMilliseconds()
                )
            }
        )
        
        return moshi.adapter(Map::class.java).indent("  ").toJson(data)
    }
    
    fun saveToFile(
        context: Context,
        content: String,
        fileName: String,
        mimeType: String = "text/plain"
    ): Result<File> {
        return try {
            val downloadsDir = context.getExternalFilesDir(Environment.DIRECTORY_DOCUMENTS)
                ?: context.filesDir
            
            val file = File(downloadsDir, fileName)
            FileWriter(file).use { writer ->
                writer.write(content)
            }
            
            Result.success(file)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    fun shareFile(
        context: Context,
        file: File,
        mimeType: String = "text/plain"
    ) {
        val uri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.fileprovider",
            file
        )
        
        val shareIntent = Intent(Intent.ACTION_SEND).apply {
            type = mimeType
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        
        context.startActivity(
            Intent.createChooser(shareIntent, "分享文件")
        )
    }
    
    fun shareText(
        context: Context,
        text: String,
        title: String = "分享内容"
    ) {
        val shareIntent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, text)
        }
        
        context.startActivity(
            Intent.createChooser(shareIntent, title)
        )
    }
    
    fun generateExportFileName(prefix: String, extension: String): String {
        val timestamp = dateFormat.format(Date())
        return "${prefix}_$timestamp.$extension"
    }
    
    private fun formatInstant(instant: kotlinx.datetime.Instant): String {
        val local = instant.toLocalDateTime(TimeZone.currentSystemDefault())
        return "${local.year}-${local.monthNumber.toString().padStart(2, '0')}-${
            local.dayOfMonth.toString().padStart(2, '0')
        } ${local.hour.toString().padStart(2, '0')}:${
            local.minute.toString().padStart(2, '0')
        }"
    }
}
