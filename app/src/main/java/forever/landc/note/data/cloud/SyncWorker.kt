package forever.landc.note.data.cloud

import android.content.Context
import androidx.hilt.work.HiltWorker
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import dagger.assisted.Assisted
import dagger.assisted.AssistedInject

@HiltWorker
class SyncWorker @AssistedInject constructor(
    @Assisted context: Context,
    @Assisted params: WorkerParameters,
    private val syncManager: SyncManager
) : CoroutineWorker(context, params) {

    override suspend fun doWork(): Result {
        return try {
            val syncResult = syncManager.performFullSync()

            syncResult.fold(
                onSuccess = {
                    Result.success()
                },
                onFailure = { error ->
                    Result.retry()
                }
            )
        } catch (e: Exception) {
            Result.retry()
        }
    }
}
