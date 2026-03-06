package forever.landc.note.util

import android.content.Context
import android.net.Uri
import forever.landc.note.data.model.*
import com.squareup.moshi.Moshi
import com.squareup.moshi.kotlin.reflect.KotlinJsonAdapterFactory
import kotlinx.datetime.Instant
import java.util.UUID

object ImportManager {
    
    private val moshi = Moshi.Builder()
        .addLast(KotlinJsonAdapterFactory())
        .build()
    
    suspend fun importFromJson(
        context: Context,
        uri: Uri,
        onProgress: (Int, Int) -> Unit = { _, _ -> }
    ): Result<ImportResult> {
        return try {
            val jsonString = context.contentResolver.openInputStream(uri)?.use { input ->
                input.bufferedReader().readText()
            } ?: return Result.failure(IllegalArgumentException("无法读取文件"))
            
            @Suppress("UNCHECKED_CAST")
            val data = moshi.adapter(Map::class.java).fromJson(jsonString) as Map<String, Any>
            
            val notebooks = (data["notebooks"] as? List<Map<String, Any>>)?.map { map ->
                Notebook(
                    id = map["id"] as? String ?: UUID.randomUUID().toString(),
                    name = map["name"] as? String ?: "未命名笔记本",
                    createdAt = (map["createdAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST,
                    updatedAt = (map["updatedAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST,
                    color = map["color"] as? String ?: "#2196F3",
                    sortOrder = (map["sortOrder"] as? Number)?.toInt() ?: 0,
                    parentId = map["parentId"] as? String,
                    isExpanded = map["isExpanded"] as? Boolean ?: true
                )
            } ?: emptyList()
            
            val documents = (data["documents"] as? List<Map<String, Any>>)?.map { map ->
                Document(
                    id = map["id"] as? String ?: UUID.randomUUID().toString(),
                    notebookId = map["notebookId"] as? String ?: "",
                    title = map["title"] as? String ?: "无标题",
                    content = map["content"] as? String ?: "",
                    createdAt = (map["createdAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST,
                    updatedAt = (map["updatedAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST,
                    isFavorite = map["isFavorite"] as? Boolean ?: false,
                    folderId = map["folderId"] as? String
                )
            } ?: emptyList()
            
            val taskLists = (data["taskLists"] as? List<Map<String, Any>>)?.map { map ->
                TaskList(
                    id = map["id"] as? String ?: UUID.randomUUID().toString(),
                    name = map["name"] as? String ?: "未命名列表",
                    color = map["color"] as? String ?: "#4CAF50",
                    createdAt = (map["createdAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST,
                    sortOrder = (map["sortOrder"] as? Number)?.toInt() ?: 0,
                    isDefault = map["isDefault"] as? Boolean ?: false
                )
            } ?: emptyList()
            
            val tasks = (data["tasks"] as? List<Map<String, Any>>)?.map { map ->
                Task(
                    id = map["id"] as? String ?: UUID.randomUUID().toString(),
                    listId = map["listId"] as? String ?: "",
                    title = map["title"] as? String ?: "无标题任务",
                    description = map["description"] as? String ?: "",
                    dueDate = (map["dueDate"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    },
                    reminderTime = (map["reminderTime"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    },
                    priority = (map["priority"] as? Number)?.toInt() ?: 0,
                    isCompleted = map["isCompleted"] as? Boolean ?: false,
                    completedAt = (map["completedAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    },
                    createdAt = (map["createdAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST,
                    updatedAt = (map["updatedAt"] as? Number)?.let {
                        Instant.fromEpochMilliseconds(it.toLong())
                    } ?: Instant.Companion.DISTANT_PAST
                )
            } ?: emptyList()
            
            Result.success(
                ImportResult(
                    notebooks = notebooks,
                    documents = documents,
                    taskLists = taskLists,
                    tasks = tasks
                )
            )
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    suspend fun importMarkdownAsDocument(
        context: Context,
        uri: Uri,
        notebookId: String
    ): Result<Document> {
        return try {
            val content = context.contentResolver.openInputStream(uri)?.use { input ->
                input.bufferedReader().readText()
            } ?: return Result.failure(IllegalArgumentException("无法读取文件"))
            
            val lines = content.lines()
            val title = extractTitleFromMarkdown(lines)
            val body = if (lines.firstOrNull()?.startsWith("---") == true) {
                val endIndex = lines.drop(1).indexOfFirst { it.startsWith("---") }.let { if (it >= 0) it + 1 else -1 }
                if (endIndex > 0) {
                    lines.drop(endIndex + 1).joinToString("\n")
                } else {
                    content
                }
            } else {
                content
            }
            
            val now = Instant.Companion.fromEpochMilliseconds(
                kotlinx.datetime.Clock.System.now().toEpochMilliseconds()
            )
            
            Result.success(
                Document(
                    id = UUID.randomUUID().toString(),
                    notebookId = notebookId,
                    title = title,
                    content = body,
                    createdAt = now,
                    updatedAt = now
                )
            )
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    private fun extractTitleFromMarkdown(lines: List<String>): String {
        for (line in lines) {
            if (line.startsWith("# ")) {
                return line.removePrefix("# ").trim()
            }
        }
        return "导入的笔记"
    }
}

data class ImportResult(
    val notebooks: List<Notebook>,
    val documents: List<Document>,
    val taskLists: List<TaskList>,
    val tasks: List<Task>
) {
    val totalCount: Int
        get() = notebooks.size + documents.size + taskLists.size + tasks.size
}
