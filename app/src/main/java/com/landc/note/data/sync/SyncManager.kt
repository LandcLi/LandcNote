package com.landc.note.data.sync

import android.content.Context
import androidx.hilt.work.HiltWorker
import androidx.work.*
import com.landc.note.data.model.*
import com.landc.note.data.repository.NoteRepository
import com.landc.note.data.repository.TodoRepository
import com.landc.note.data.storage.AppDatabase
import com.squareup.moshi.Moshi
import com.squareup.moshi.kotlin.reflect.KotlinJsonAdapterFactory
import dagger.assisted.Assisted
import dagger.assisted.AssistedInject
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.datetime.Clock
import kotlinx.datetime.Instant
import java.util.UUID
import java.util.concurrent.TimeUnit

data class SyncMetadata(
    val lastSyncTime: Long = 0,
    val deviceId: String = "",
    val version: Int = 1,
    val checksums: Map<String, String> = emptyMap()
)

data class ConflictResolution(
    val localItem: Any?,
    val remoteItem: Any?,
    val resolution: ResolutionStrategy
)

enum class ResolutionStrategy {
    KEEP_LOCAL,
    KEEP_REMOTE,
    MERGE,
    KEEP_NEWER
}

@HiltWorker
class SyncWorker @AssistedInject constructor(
    @Assisted context: Context,
    @Assisted workerParams: WorkerParameters,
    private val noteRepository: NoteRepository,
    private val todoRepository: TodoRepository,
    private val syncPreferences: SyncPreferences,
    private val cloudStorageService: CloudStorageService,
    private val database: AppDatabase
) : CoroutineWorker(context, workerParams) {
    
    private val moshi = Moshi.Builder()
        .addLast(KotlinJsonAdapterFactory())
        .build()
    
    override suspend fun doWork(): Result {
        return try {
            performSync()
            Result.success()
        } catch (e: Exception) {
            e.printStackTrace()
            Result.retry()
        }
    }
    
    private suspend fun performSync() {
        val config = syncPreferences.cloudConfig.first()
        
        if (!config.isEnabled) {
            return
        }
        
        if (!cloudStorageService.initialize(config)) {
            throw IllegalStateException("Failed to initialize cloud storage")
        }
        
        val lastSyncTime = syncPreferences.syncStatus.first().lastSyncTime
        
        syncNotebooks(lastSyncTime)
        syncDocuments(lastSyncTime)
        syncTaskLists(lastSyncTime)
        syncTasks(lastSyncTime)
        
        syncPreferences.updateLastSyncTime(Clock.System.now())
    }
    
    private suspend fun syncNotebooks(lastSyncTime: Instant?) {
        val localNotebooks = noteRepository.getAllNotebooks().first()
        val remoteNotebookKeys = cloudStorageService.listFiles(
            cloudStorageService.getUserPath() + "notebooks/"
        ).getOrNull() ?: return
        
        for (notebook in localNotebooks) {
            if (lastSyncTime == null || notebook.updatedAt > lastSyncTime) {
                val json = moshi.adapter(Notebook::class.java).toJson(notebook)
                cloudStorageService.uploadFile(
                    cloudStorageService.getNotebookPath(notebook.id),
                    json.toByteArray()
                )
            }
        }
        
        for (key in remoteNotebookKeys) {
            val notebookId = key.substringAfterLast("/").removeSuffix(".json")
            val local = localNotebooks.find { it.id == notebookId }
            
            if (local == null) {
                val remoteJson = cloudStorageService.downloadFileAsString(key).getOrNull()
                remoteJson?.let {
                    val remote = moshi.adapter(Notebook::class.java).fromJson(it)
                    remote?.let { notebook ->
                        database.notebookDao().insert(notebook)
                    }
                }
            }
        }
    }
    
    private suspend fun syncDocuments(lastSyncTime: Instant?) {
        val localDocuments = noteRepository.getAllDocuments().first()
        val remoteDocKeys = cloudStorageService.listFiles(
            cloudStorageService.getUserPath() + "documents/"
        ).getOrNull() ?: return
        
        for (doc in localDocuments) {
            if (lastSyncTime == null || doc.updatedAt > lastSyncTime) {
                val meta = mapOf(
                    "id" to doc.id,
                    "notebookId" to doc.notebookId,
                    "title" to doc.title,
                    "tags" to doc.tags,
                    "isFavorite" to doc.isFavorite,
                    "createdAt" to doc.createdAt.toEpochMilliseconds(),
                    "updatedAt" to doc.updatedAt.toEpochMilliseconds()
                )
                val metaJson = moshi.adapter(Map::class.java).toJson(meta)
                
                cloudStorageService.uploadFile(
                    cloudStorageService.getDocumentMetaPath(doc.id),
                    metaJson.toByteArray()
                )
                cloudStorageService.uploadFile(
                    cloudStorageService.getDocumentPath(doc.id),
                    doc.content.toByteArray()
                )
            }
        }
        
        val metaKeys = remoteDocKeys.filter { it.endsWith(".json") }
        for (key in metaKeys) {
            val docId = key.substringAfterLast("/").removeSuffix(".json")
            val local = localDocuments.find { it.id == docId }
            
            if (local == null) {
                val metaJson = cloudStorageService.downloadFileAsString(key).getOrNull()
                val contentJson = cloudStorageService.downloadFileAsString(
                    cloudStorageService.getDocumentPath(docId)
                ).getOrNull()
                
                metaJson?.let {
                    @Suppress("UNCHECKED_CAST")
                    val meta = moshi.adapter(Map::class.java).fromJson(it) as Map<String, Any>
                    val doc = Document(
                        id = meta["id"] as String,
                        notebookId = meta["notebookId"] as String,
                        title = meta["title"] as String,
                        content = contentJson ?: "",
                        tags = (meta["tags"] as? List<String>) ?: emptyList(),
                        isFavorite = meta["isFavorite"] as? Boolean ?: false,
                        createdAt = Instant.fromEpochMilliseconds(
                            (meta["createdAt"] as Number).toLong()
                        ),
                        updatedAt = Instant.fromEpochMilliseconds(
                            (meta["updatedAt"] as Number).toLong()
                        )
                    )
                    database.documentDao().insert(doc)
                }
            }
        }
    }
    
    private suspend fun syncTaskLists(lastSyncTime: Instant?) {
        val localLists = todoRepository.getAllTaskLists().first()
        val listsPath = cloudStorageService.getTaskListPath()
        
        val localListsJson = moshi.adapter(List::class.java).toJson(localLists)
        cloudStorageService.uploadFile(
            listsPath,
            localListsJson.toByteArray()
        )
        
        val remoteListsJson = cloudStorageService.downloadFileAsString(listsPath).getOrNull()
        remoteListsJson?.let {
            @Suppress("UNCHECKED_CAST")
            val remoteLists = moshi.adapter(List::class.java).fromJson(it) as List<Map<String, Any>>
            
            for (remoteList in remoteLists) {
                val localList = localLists.find { it.id == remoteList["id"] as String }
                if (localList == null) {
                    val taskList = TaskList(
                        id = remoteList["id"] as String,
                        name = remoteList["name"] as String,
                        color = remoteList["color"] as? String ?: "#4CAF50",
                        createdAt = Instant.fromEpochMilliseconds(
                            (remoteList["createdAt"] as Number).toLong()
                        ),
                        sortOrder = (remoteList["sortOrder"] as? Number)?.toInt() ?: 0,
                        isDefault = remoteList["isDefault"] as? Boolean ?: false
                    )
                    database.taskListDao().insert(taskList)
                }
            }
        }
    }
    
    private suspend fun syncTasks(lastSyncTime: Instant?) {
        val localTasks = todoRepository.getAllTasks().first()
        val remoteTaskKeys = cloudStorageService.listFiles(
            cloudStorageService.getUserPath() + "todos/tasks/"
        ).getOrNull() ?: return
        
        for (task in localTasks) {
            if (lastSyncTime == null || task.updatedAt > lastSyncTime) {
                val json = moshi.adapter(Task::class.java).toJson(task)
                cloudStorageService.uploadFile(
                    cloudStorageService.getTaskPath(task.id),
                    json.toByteArray()
                )
            }
        }
        
        for (key in remoteTaskKeys) {
            val taskId = key.substringAfterLast("/").removeSuffix(".json")
            val local = localTasks.find { it.id == taskId }
            
            if (local == null) {
                val remoteJson = cloudStorageService.downloadFileAsString(key).getOrNull()
                remoteJson?.let {
                    val remote = moshi.adapter(Task::class.java).fromJson(it)
                    remote?.let { task ->
                        database.taskDao().insert(task)
                    }
                }
            }
        }
    }
}

class SyncManager @Inject constructor(
    private val workManager: WorkManager,
    private val syncPreferences: SyncPreferences,
    private val cloudStorageService: CloudStorageService
) {
    companion object {
        const val SYNC_WORK_NAME = "sync_work"
        const val SYNC_PERIODIC_WORK_NAME = "sync_periodic_work"
    }
    
    fun scheduleImmediateSync() {
        val syncWork = OneTimeWorkRequestBuilder<SyncWorker>()
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(NetworkType.CONNECTED)
                    .build()
            )
            .build()
        
        workManager.enqueueUniqueWork(
            SYNC_WORK_NAME,
            ExistingWorkPolicy.REPLACE,
            syncWork
        )
    }
    
    fun schedulePeriodicSync(intervalHours: Long = 1) {
        val periodicSyncWork = PeriodicWorkRequestBuilder<SyncWorker>(
            intervalHours, TimeUnit.HOURS
        )
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(NetworkType.CONNECTED)
                    .setRequiresBatteryNotLow(true)
                    .build()
            )
            .build()
        
        workManager.enqueueUniquePeriodicWork(
            SYNC_PERIODIC_WORK_NAME,
            ExistingPeriodicWorkPolicy.KEEP,
            periodicSyncWork
        )
    }
    
    fun cancelSync() {
        workManager.cancelUniqueWork(SYNC_WORK_NAME)
        workManager.cancelUniquePeriodicWork(SYNC_PERIODIC_WORK_NAME)
    }
    
    suspend fun getSyncWorkInfo(): Flow<WorkInfo?> {
        return workManager.getWorkInfosForUniqueWorkFlow(SYNC_WORK_NAME)
            .map { it.firstOrNull() }
    }
}
