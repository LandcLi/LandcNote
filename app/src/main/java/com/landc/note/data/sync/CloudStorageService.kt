package com.landc.note.data.sync

import android.content.Context
import com.aliyun.oss.ClientConfiguration
import com.aliyun.oss.OSS
import com.aliyun.oss.OSSClient
import com.aliyun.oss.common.auth.OSSCredentialProvider
import com.aliyun.oss.common.auth.OSSPlainTextAKSKCredentialProvider
import com.aliyun.oss.model.OSSObject
import com.landc.note.data.model.CloudConfig
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.BufferedReader
import java.io.ByteArrayOutputStream
import java.io.InputStream
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class CloudStorageService @Inject constructor(
    @ApplicationContext private val context: Context
) {
    private var ossClient: OSS? = null
    private var currentConfig: CloudConfig? = null
    
    fun initialize(config: CloudConfig): Boolean {
        if (!config.isEnabled || config.endpoint.isBlank() || config.bucketName.isBlank()) {
            return false
        }
        
        try {
            val credentialProvider: OSSCredentialProvider = 
                OSSPlainTextAKSKCredentialProvider(
                    config.accessKeyId,
                    config.accessKeySecret
                )
            
            val conf = ClientConfiguration().apply {
                connectionTimeout = 15000
                socketTimeout = 15000
                maxConcurrentRequest = 5
                maxErrorRetry = 3
            }
            
            ossClient = OSSClient(
                context.applicationContext,
                config.endpoint,
                credentialProvider,
                conf
            )
            
            currentConfig = config
            return true
        } catch (e: Exception) {
            e.printStackTrace()
            return false
        }
    }
    
    suspend fun uploadFile(
        objectKey: String,
        data: ByteArray,
        contentType: String = "application/json"
    ): Result<String> = withContext(Dispatchers.IO) {
        try {
            val client = ossClient ?: return@withContext Result.failure(
                IllegalStateException("OSS client not initialized")
            )
            val bucket = currentConfig?.bucketName ?: return@withContext Result.failure(
                IllegalStateException("Bucket not configured")
            )
            
            client.putObject(bucket, objectKey, data.inputStream(), null)
            
            Result.success(objectKey)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    suspend fun uploadFile(
        objectKey: String,
        inputStream: InputStream,
        contentType: String = "application/octet-stream"
    ): Result<String> = withContext(Dispatchers.IO) {
        try {
            val client = ossClient ?: return@withContext Result.failure(
                IllegalStateException("OSS client not initialized")
            )
            val bucket = currentConfig?.bucketName ?: return@withContext Result.failure(
                IllegalStateException("Bucket not configured")
            )
            
            client.putObject(bucket, objectKey, inputStream, null)
            
            Result.success(objectKey)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    suspend fun downloadFile(objectKey: String): Result<ByteArray> = withContext(Dispatchers.IO) {
        try {
            val client = ossClient ?: return@withContext Result.failure(
                IllegalStateException("OSS client not initialized")
            )
            val bucket = currentConfig?.bucketName ?: return@withContext Result.failure(
                IllegalStateException("Bucket not configured")
            )
            
            val ossObject: OSSObject = client.getObject(bucket, objectKey)
            val outputStream = ByteArrayOutputStream()
            ossObject.objectContent.use { input ->
                outputStream.use { output ->
                    input.copyTo(output)
                }
            }
            
            Result.success(outputStream.toByteArray())
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    suspend fun downloadFileAsString(objectKey: String): Result<String> = withContext(Dispatchers.IO) {
        try {
            val bytes = downloadFile(objectKey).getOrThrow()
            Result.success(String(bytes, Charsets.UTF_8))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    suspend fun deleteFile(objectKey: String): Result<Unit> = withContext(Dispatchers.IO) {
        try {
            val client = ossClient ?: return@withContext Result.failure(
                IllegalStateException("OSS client not initialized")
            )
            val bucket = currentConfig?.bucketName ?: return@withContext Result.failure(
                IllegalStateException("Bucket not configured")
            )
            
            client.deleteObject(bucket, objectKey)
            Result.success(Unit)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    suspend fun fileExists(objectKey: String): Boolean = withContext(Dispatchers.IO) {
        try {
            val client = ossClient ?: return@withContext false
            val bucket = currentConfig?.bucketName ?: return@withContext false
            
            client.doesObjectExist(bucket, objectKey)
        } catch (e: Exception) {
            false
        }
    }
    
    suspend fun listFiles(prefix: String): Result<List<String>> = withContext(Dispatchers.IO) {
        try {
            val client = ossClient ?: return@withContext Result.failure(
                IllegalStateException("OSS client not initialized")
            )
            val bucket = currentConfig?.bucketName ?: return@withContext Result.failure(
                IllegalStateException("Bucket not configured")
            )
            
            val result = client.listObjects(bucket, prefix)
            val keys = result.objectSummaries.map { it.key }
            Result.success(keys)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    
    fun getUserPath(): String {
        val userId = currentConfig?.userId ?: "default"
        return "$userId/"
    }
    
    fun getNotebookPath(notebookId: String): String {
        return "${getUserPath()}notebooks/$notebookId.json"
    }
    
    fun getDocumentPath(documentId: String): String {
        return "${getUserPath()}documents/$documentId.md"
    }
    
    fun getDocumentMetaPath(documentId: String): String {
        return "${getUserPath()}documents/$documentId.json"
    }
    
    fun getTaskListPath(): String {
        return "${getUserPath()}todos/lists.json"
    }
    
    fun getTaskPath(taskId: String): String {
        return "${getUserPath()}todos/tasks/$taskId.json"
    }
    
    fun getMetaIndexPath(): String {
        return "${getUserPath()}meta.json"
    }
}
