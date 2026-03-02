package forever.landc.note.data.cloud.provider

import android.net.Uri
import java.io.File

enum class CloudProviderType {
    TENCENT_COS,
    ALIYUN_OSS,
    AWS_S3,
    CUSTOM
}

data class CloudConfig(
    val providerType: CloudProviderType,
    val endpoint: String,
    val bucketName: String,
    val region: String = "",
    val accessKeyId: String,
    val accessKeySecret: String,
    val securityToken: String? = null,
    val customParams: Map<String, String> = emptyMap()
)

data class CloudFileInfo(
    val fileName: String,
    val remotePath: String,
    val url: String,
    val lastModified: Long,
    val size: Long
)

data class UploadProgress(
    val currentBytes: Long,
    val totalBytes: Long,
    val progress: Float
) {
    val isCompleted: Boolean get() = currentBytes >= totalBytes && totalBytes > 0
}

sealed class CloudResult<out T> {
    data class Success<T>(val data: T) : CloudResult<T>()
    data class Error(val exception: Exception, val message: String? = null) : CloudResult<Nothing>()
    
    inline fun onSuccess(action: (T) -> Unit): CloudResult<T> {
        if (this is Success) action(data)
        return this
    }
    
    inline fun onError(action: (Exception) -> Unit): CloudResult<T> {
        if (this is Error) action(exception)
        return this
    }
}

interface CloudStorageProvider {
    
    val providerType: CloudProviderType
    
    val providerName: String
    
    suspend fun initialize(config: CloudConfig): CloudResult<Unit>
    
    fun isInitialized(): Boolean
    
    suspend fun uploadFile(
        localUri: Uri,
        remotePath: String,
        progressCallback: ((UploadProgress) -> Unit)? = null
    ): CloudResult<String>
    
    suspend fun uploadData(
        data: ByteArray,
        remotePath: String
    ): CloudResult<String>
    
    suspend fun downloadFile(
        remotePath: String,
        localFile: File
    ): CloudResult<File>
    
    suspend fun downloadData(remotePath: String): CloudResult<ByteArray>
    
    suspend fun deleteFile(remotePath: String): CloudResult<Unit>
    
    suspend fun listFiles(prefix: String = ""): CloudResult<List<CloudFileInfo>>
    
    suspend fun fileExists(remotePath: String): CloudResult<Boolean>
    
    suspend fun getFileUrl(remotePath: String): CloudResult<String>
    
    fun release()
}
