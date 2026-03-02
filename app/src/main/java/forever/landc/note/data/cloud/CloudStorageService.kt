package forever.landc.note.data.cloud

import android.net.Uri
import forever.landc.note.data.cloud.provider.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class CloudStorageService @Inject constructor(
    private val providerFactory: CloudProviderFactory
) {
    private var currentProvider: CloudStorageProvider? = null
    private var currentConfig: CloudConfig? = null

    fun initialize(config: CloudConfig): Result<Unit> {
        return try {
            val provider = providerFactory.getProvider(config.providerType)
            currentProvider = provider
            currentConfig = config
            
            val result = kotlinx.coroutines.runBlocking {
                provider.initialize(config)
            }
            
            when (result) {
                is CloudResult.Success -> Result.success(Unit)
                is CloudResult.Error -> Result.failure(result.exception)
            }
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    fun isInitialized(): Boolean = currentProvider?.isInitialized() ?: false

    fun getCurrentProviderType(): CloudProviderType? = currentConfig?.providerType

    fun getSupportedProviders(): List<CloudProviderFactory.ProviderInfo> {
        return providerFactory.getSupportedProviders().map {
            providerFactory.getProviderInfo(it)
        }
    }

    suspend fun uploadFile(
        localUri: Uri,
        remotePath: String,
        progressCallback: ((UploadProgress) -> Unit)? = null
    ): Result<String> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.uploadFile(localUri, remotePath, progressCallback)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun uploadData(
        data: ByteArray,
        remotePath: String
    ): Result<String> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.uploadData(data, remotePath)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun downloadFile(
        remotePath: String,
        localFile: File
    ): Result<File> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.downloadFile(remotePath, localFile)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun downloadData(remotePath: String): Result<ByteArray> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.downloadData(remotePath)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun deleteFile(remotePath: String): Result<Unit> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.deleteFile(remotePath)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun listFiles(prefix: String = ""): Result<List<CloudFileInfo>> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.listFiles(prefix)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun fileExists(remotePath: String): Result<Boolean> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.fileExists(remotePath)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    suspend fun getFileUrl(remotePath: String): Result<String> = withContext(Dispatchers.IO) {
        val provider = currentProvider ?: return@withContext Result.failure(
            IllegalStateException("云存储未初始化")
        )

        when (val result = provider.getFileUrl(remotePath)) {
            is CloudResult.Success -> Result.success(result.data)
            is CloudResult.Error -> Result.failure(result.exception)
        }
    }

    fun release() {
        currentProvider?.release()
        currentProvider = null
        currentConfig = null
    }
}
