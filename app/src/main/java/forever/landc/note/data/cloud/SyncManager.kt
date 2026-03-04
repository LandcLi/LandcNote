package forever.landc.note.data.cloud

import android.content.Context
import androidx.work.*
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import forever.landc.note.data.repository.NoteRepository
import forever.landc.note.data.repository.TodoRepository
import com.squareup.moshi.Moshi
import com.squareup.moshi.kotlin.reflect.KotlinJsonAdapterFactory
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import java.io.File
import java.util.concurrent.TimeUnit
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class SyncManager @Inject constructor(
    @ApplicationContext private val context: Context,
    private val cloudStorage: CloudStorageService,
    private val noteRepository: NoteRepository,
    private val todoRepository: TodoRepository,
    private val syncPreferences: SyncPreferences
) {
    private val moshi = Moshi.Builder()
        .addLast(KotlinJsonAdapterFactory())
        .build()

    data class SyncData(
        val notebooks: List<Notebook> = emptyList(),
        val documents: List<Document> = emptyList(),
        val taskLists: List<TaskList> = emptyList(),
        val tasks: List<Task> = emptyList(),
        val syncTime: Long = System.currentTimeMillis()
    )

    suspend fun performFullSync(): Result<SyncResult> {
        return try {
            if (!cloudStorage.isInitialized()) {
                return Result.failure(IllegalStateException("Cloud storage not initialized"))
            }

            val localData = SyncData(
                notebooks = noteRepository.getAllNotebooksList(),
                documents = noteRepository.getAllDocumentsList(),
                taskLists = todoRepository.getAllTaskListsList(),
                tasks = todoRepository.getAllTasksList()
            )

            val syncFileName = "sync_${System.currentTimeMillis()}.json"
            val adapter = moshi.adapter(SyncData::class.java)
            val syncData = adapter.toJson(localData)

            val uploadResult = cloudStorage.uploadData(
                syncData.toByteArray(),
                "sync/$syncFileName"
            )

            uploadResult.onSuccess { url ->
                syncPreferences.saveLastSyncTime(System.currentTimeMillis())
                syncPreferences.saveLastSyncUrl(url)
            }

            uploadResult.map { SyncResult.Success(it) }
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    suspend fun restoreFromCloud(remotePath: String): Result<SyncData> {
        return try {
            if (!cloudStorage.isInitialized()) {
                return Result.failure(IllegalStateException("Cloud storage not initialized"))
            }

            val downloadResult = cloudStorage.downloadData(remotePath)

            downloadResult.map { data ->
                val json = String(data)
                val adapter = moshi.adapter(SyncData::class.java)
                adapter.fromJson(json) ?: throw IllegalStateException("Failed to parse sync data")
            }
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    fun schedulePeriodicSync(intervalHours: Int = 24) {
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(NetworkType.CONNECTED)
            .build()

        val syncWorkRequest = PeriodicWorkRequestBuilder<SyncWorker>(intervalHours.toLong(), TimeUnit.HOURS)
            .setConstraints(constraints)
            .build()

        WorkManager.getInstance(context).enqueueUniquePeriodicWork(
            "sync_work",
            ExistingPeriodicWorkPolicy.KEEP,
            syncWorkRequest
        )
    }

    fun cancelPeriodicSync() {
        WorkManager.getInstance(context).cancelUniqueWork("sync_work")
    }

    fun getSyncStatus(): Flow<SyncStatus> = flow {
        emit(SyncStatus.Idle)
    }
}

sealed class SyncResult {
    data class Success(val url: String) : SyncResult()
    data class Error(val message: String) : SyncResult()
}

sealed class SyncStatus {
    object Idle : SyncStatus()
    object Syncing : SyncStatus()
    object Success : SyncStatus()
    data class Error(val message: String) : SyncStatus()
}
