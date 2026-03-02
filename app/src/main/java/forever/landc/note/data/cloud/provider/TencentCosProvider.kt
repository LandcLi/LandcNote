package forever.landc.note.data.cloud.provider

import android.content.Context
import android.net.Uri
import android.util.Log
import com.tencent.cos.xml.*
import com.tencent.cos.xml.common.*
import com.tencent.cos.xml.exception.*
import com.tencent.cos.xml.listener.*
import com.tencent.cos.xml.model.*
import com.tencent.cos.xml.model.object.*
import com.tencent.cos.xml.model.bucket.*
import com.tencent.cos.xml.model.service.*
import com.tencent.cos.xml.transfer.*
import com.tencent.qcloud.core.auth.*
import com.tencent.qcloud.core.common.*
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileInputStream
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

@Singleton
class TencentCosProvider @Inject constructor(
    @ApplicationContext private val context: Context
) : CloudStorageProvider {

    override val providerType: CloudProviderType = CloudProviderType.TENCENT_COS
    override val providerName: String = "腾讯云COS"

    private var cosXmlService: CosXmlService? = null
    private var config: CloudConfig? = null
    private var initialized: Boolean = false

    companion object {
        private const val TAG = "TencentCosProvider"
    }

    override suspend fun initialize(config: CloudConfig): CloudResult<Unit> = withContext(Dispatchers.IO) {
        return@withContext try {
            this@TencentCosProvider.config = config
            
            val region = config.region.ifEmpty { "ap-guangzhou" }
            
            val credentialProvider = object : QCloudCredentialProvider {
                override fun getCredentials(): QCloudCredentials {
                    return BasicQCloudCredentials(
                        config.accessKeyId,
                        config.accessKeySecret,
                        config.securityToken
                    )
                }

                override fun getCredentials(qCloudCredential: QCloudCredential?): QCloudCredentials {
                    return getCredentials()
                }

                override fun refresh() {}
            }

            val serviceConfig = CosXmlServiceConfig.Builder()
                .setRegion(region)
                .isHttps(true)
                .setDebuggable(false)
                .builder()

            cosXmlService = CosXmlService(context, serviceConfig, credentialProvider)
            
            initialized = true
            Log.d(TAG, "腾讯云COS初始化成功, region: $region, bucket: ${config.bucketName}")
            CloudResult.Success(Unit)
        } catch (e: Exception) {
            Log.e(TAG, "初始化腾讯云COS失败", e)
            CloudResult.Error(e, "初始化腾讯云COS失败: ${e.message}")
        }
    }

    override fun isInitialized(): Boolean = initialized

    override suspend fun uploadFile(
        localUri: Uri,
        remotePath: String,
        progressCallback: ((UploadProgress) -> Unit)?
    ): CloudResult<String> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val localPath = getRealPathFromUri(localUri)
                ?: return@withContext CloudResult.Error(IllegalArgumentException("无法解析文件路径"))

            val result = suspendCancellableCoroutine<String> { continuation ->
                val transferConfig = TransferConfig.Builder().build()
                val transferManager = TransferManager(cosXmlService, transferConfig)

                val uploadRequest = PutObjectRequest(
                    currentConfig.bucketName,
                    remotePath,
                    localPath
                )

                uploadRequest.setProgressCallback { progress, max ->
                    progressCallback?.invoke(
                        UploadProgress(
                            currentBytes = progress.toLong(),
                            totalBytes = max.toLong(),
                            progress = if (max > 0) progress.toFloat() / max else 0f
                        )
                    )
                }

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        val url = "https://${currentConfig.bucketName}.cos.${currentConfig.region}.myqcloud.com/$remotePath"
                        Log.d(TAG, "文件上传成功: $url")
                        continuation.resume(url)
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        val error = exception ?: serviceException
                        Log.e(TAG, "文件上传失败", error)
                        continuation.resumeWithException(
                            error ?: Exception("上传失败: 未知错误")
                        )
                    }
                }

                uploadRequest.setCosXmlResultListener(cosXmlResultCallback)
                
                continuation.invokeOnCancellation {
                    transferManager.stop()
                }

                transferManager.upload(uploadRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "上传文件失败", e)
            CloudResult.Error(e, "上传文件失败: ${e.message}")
        }
    }

    override suspend fun uploadData(
        data: ByteArray,
        remotePath: String
    ): CloudResult<String> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val result = suspendCancellableCoroutine<String> { continuation ->
                val uploadRequest = PutObjectRequest(
                    currentConfig.bucketName,
                    remotePath,
                    ByteArrayInputStream(data)
                )
                uploadRequest.setLength(data.size.toLong())

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        val url = "https://${currentConfig.bucketName}.cos.${currentConfig.region}.myqcloud.com/$remotePath"
                        Log.d(TAG, "数据上传成功: $url")
                        continuation.resume(url)
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        val error = exception ?: serviceException
                        Log.e(TAG, "数据上传失败", error)
                        continuation.resumeWithException(
                            error ?: Exception("上传失败: 未知错误")
                        )
                    }
                }

                uploadRequest.setCosXmlResultListener(cosXmlResultCallback)
                cosXmlService?.putObjectAsync(uploadRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "上传数据失败", e)
            CloudResult.Error(e, "上传数据失败: ${e.message}")
        }
    }

    override suspend fun downloadFile(
        remotePath: String,
        localFile: File
    ): CloudResult<File> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val result = suspendCancellableCoroutine<File> { continuation ->
                val downloadRequest = GetObjectRequest(
                    currentConfig.bucketName,
                    remotePath,
                    localFile.absolutePath
                )

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        Log.d(TAG, "文件下载成功: ${localFile.absolutePath}")
                        continuation.resume(localFile)
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        val error = exception ?: serviceException
                        Log.e(TAG, "文件下载失败", error)
                        continuation.resumeWithException(
                            error ?: Exception("下载失败: 未知错误")
                        )
                    }
                }

                downloadRequest.setCosXmlResultListener(cosXmlResultCallback)
                cosXmlService?.getObjectAsync(downloadRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "下载文件失败", e)
            CloudResult.Error(e, "下载文件失败: ${e.message}")
        }
    }

    override suspend fun downloadData(remotePath: String): CloudResult<ByteArray> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val result = suspendCancellableCoroutine<ByteArray> { continuation ->
                val downloadRequest = GetObjectRequest(
                    currentConfig.bucketName,
                    remotePath
                )

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        val getObjectResult = result as? GetObjectResult
                        val inputStream = getObjectResult?.inputStream
                        if (inputStream != null) {
                            val data = inputStream.readBytes()
                            inputStream.close()
                            Log.d(TAG, "数据下载成功, 大小: ${data.size}")
                            continuation.resume(data)
                        } else {
                            continuation.resumeWithException(Exception("下载数据为空"))
                        }
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        val error = exception ?: serviceException
                        Log.e(TAG, "数据下载失败", error)
                        continuation.resumeWithException(
                            error ?: Exception("下载失败: 未知错误")
                        )
                    }
                }

                downloadRequest.setCosXmlResultListener(cosXmlResultCallback)
                cosXmlService?.getObjectAsync(downloadRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "下载数据失败", e)
            CloudResult.Error(e, "下载数据失败: ${e.message}")
        }
    }

    override suspend fun deleteFile(remotePath: String): CloudResult<Unit> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val result = suspendCancellableCoroutine<Unit> { continuation ->
                val deleteRequest = DeleteObjectRequest(
                    currentConfig.bucketName,
                    remotePath
                )

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        Log.d(TAG, "文件删除成功: $remotePath")
                        continuation.resume(Unit)
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        val error = exception ?: serviceException
                        Log.e(TAG, "文件删除失败", error)
                        continuation.resumeWithException(
                            error ?: Exception("删除失败: 未知错误")
                        )
                    }
                }

                deleteRequest.setCosXmlResultListener(cosXmlResultCallback)
                cosXmlService?.deleteObjectAsync(deleteRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "删除文件失败", e)
            CloudResult.Error(e, "删除文件失败: ${e.message}")
        }
    }

    override suspend fun listFiles(prefix: String): CloudResult<List<CloudFileInfo>> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val result = suspendCancellableCoroutine<List<CloudFileInfo>> { continuation ->
                val listRequest = GetBucketRequest(currentConfig.bucketName)
                listRequest.prefix = prefix
                listRequest.maxKeys = 1000

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        val listBucketResult = result as? GetBucketResult
                        val contents = listBucketResult?.listBucket?.contentsList ?: emptyList()
                        
                        val fileInfoList = contents.map { content ->
                            CloudFileInfo(
                                fileName = content.key.substringAfterLast('/'),
                                remotePath = content.key,
                                url = "https://${currentConfig.bucketName}.cos.${currentConfig.region}.myqcloud.com/${content.key}",
                                lastModified = content.lastModified,
                                size = content.size
                            )
                        }
                        
                        Log.d(TAG, "列出文件成功, 数量: ${fileInfoList.size}")
                        continuation.resume(fileInfoList)
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        val error = exception ?: serviceException
                        Log.e(TAG, "列出文件失败", error)
                        continuation.resumeWithException(
                            error ?: Exception("列出文件失败: 未知错误")
                        )
                    }
                }

                listRequest.setCosXmlResultListener(cosXmlResultCallback)
                cosXmlService?.getBucketAsync(listRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "列出文件失败", e)
            CloudResult.Error(e, "列出文件失败: ${e.message}")
        }
    }

    override suspend fun fileExists(remotePath: String): CloudResult<Boolean> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized || cosXmlService == null) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val result = suspendCancellableCoroutine<Boolean> { continuation ->
                val headRequest = HeadObjectRequest(
                    currentConfig.bucketName,
                    remotePath
                )

                val cosXmlResultCallback = object : CosXmlResultListener {
                    override fun onSuccess(request: CosXmlRequest?, result: CosXmlResult?) {
                        Log.d(TAG, "文件存在: $remotePath")
                        continuation.resume(true)
                    }

                    override fun onFail(
                        request: CosXmlRequest?,
                        exception: CosXmlClientException?,
                        serviceException: CosXmlServiceException?
                    ) {
                        if (serviceException?.statusCode == 404) {
                            Log.d(TAG, "文件不存在: $remotePath")
                            continuation.resume(false)
                        } else {
                            val error = exception ?: serviceException
                            Log.e(TAG, "检查文件失败", error)
                            continuation.resumeWithException(
                                error ?: Exception("检查文件失败: 未知错误")
                            )
                        }
                    }
                }

                headRequest.setCosXmlResultListener(cosXmlResultCallback)
                cosXmlService?.headObjectAsync(headRequest)
            }

            CloudResult.Success(result)
        } catch (e: Exception) {
            Log.e(TAG, "检查文件失败", e)
            CloudResult.Error(e, "检查文件失败: ${e.message}")
        }
    }

    override suspend fun getFileUrl(remotePath: String): CloudResult<String> = withContext(Dispatchers.IO) {
        return@withContext try {
            if (!initialized) {
                return@withContext CloudResult.Error(IllegalStateException("COS未初始化"))
            }

            val currentConfig = config ?: return@withContext CloudResult.Error(
                IllegalStateException("配置为空")
            )

            val url = cosXmlService?.getObjectUrl(
                currentConfig.bucketName,
                remotePath
            ) ?: "https://${currentConfig.bucketName}.cos.${currentConfig.region}.myqcloud.com/$remotePath"

            CloudResult.Success(url)
        } catch (e: Exception) {
            CloudResult.Error(e, "获取文件URL失败: ${e.message}")
        }
    }

    override fun release() {
        initialized = false
        config = null
        cosXmlService = null
        Log.d(TAG, "腾讯云COS资源已释放")
    }

    private fun getRealPathFromUri(uri: Uri): String? {
        return when (uri.scheme) {
            "file" -> uri.path
            "content" -> {
                context.contentResolver.openInputStream(uri)?.use { input ->
                    val tempFile = File(context.cacheDir, "upload_${System.currentTimeMillis()}")
                    tempFile.outputStream().use { output ->
                        input.copyTo(output)
                    }
                    tempFile.absolutePath
                }
            }
            else -> uri.path
        }
    }
}
