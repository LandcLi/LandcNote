package forever.landc.note.data.cloud.provider

import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class CloudProviderFactory @Inject constructor(
    private val tencentCosProvider: TencentCosProvider,
    private val aliyunOssProvider: AliyunOssProvider
) {
    private val customProviders = mutableMapOf<CloudProviderType, CloudStorageProvider>()

    fun getProvider(type: CloudProviderType): CloudStorageProvider {
        return when (type) {
            CloudProviderType.TENCENT_COS -> tencentCosProvider
            CloudProviderType.ALIYUN_OSS -> aliyunOssProvider
            CloudProviderType.CUSTOM -> customProviders[type]
                ?: throw IllegalArgumentException("未注册的自定义Provider: $type")
            CloudProviderType.AWS_S3 -> throw UnsupportedOperationException("AWS S3暂不支持，请使用自定义Provider")
        }
    }

    fun registerCustomProvider(provider: CloudStorageProvider) {
        customProviders[provider.providerType] = provider
    }

    fun unregisterCustomProvider(type: CloudProviderType) {
        customProviders.remove(type)
    }

    fun getSupportedProviders(): List<CloudProviderType> {
        return listOf(
            CloudProviderType.TENCENT_COS,
            CloudProviderType.ALIYUN_OSS
        ) + customProviders.keys
    }

    fun getProviderInfo(type: CloudProviderType): ProviderInfo {
        val provider = getProvider(type)
        return ProviderInfo(
            type = type,
            name = provider.providerName,
            isAvailable = true
        )
    }

    data class ProviderInfo(
        val type: CloudProviderType,
        val name: String,
        val isAvailable: Boolean
    )
}
