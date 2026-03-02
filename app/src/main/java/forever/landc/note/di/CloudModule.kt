package forever.landc.note.di

import android.content.Context
import forever.landc.note.data.cloud.CloudStorageService
import forever.landc.note.data.cloud.SyncManager
import forever.landc.note.data.cloud.SyncPreferences
import forever.landc.note.data.cloud.provider.AliyunOssProvider
import forever.landc.note.data.cloud.provider.CloudProviderFactory
import forever.landc.note.data.cloud.provider.TencentCosProvider
import forever.landc.note.data.repository.NoteRepository
import forever.landc.note.data.repository.TodoRepository
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object CloudModule {

    @Provides
    @Singleton
    fun provideSyncPreferences(
        @ApplicationContext context: Context
    ): SyncPreferences = SyncPreferences(context)

    @Provides
    @Singleton
    fun provideTencentCosProvider(
        @ApplicationContext context: Context
    ): TencentCosProvider = TencentCosProvider(context)

    @Provides
    @Singleton
    fun provideAliyunOssProvider(
        @ApplicationContext context: Context
    ): AliyunOssProvider = AliyunOssProvider(context)

    @Provides
    @Singleton
    fun provideCloudProviderFactory(
        tencentCosProvider: TencentCosProvider,
        aliyunOssProvider: AliyunOssProvider
    ): CloudProviderFactory = CloudProviderFactory(tencentCosProvider, aliyunOssProvider)

    @Provides
    @Singleton
    fun provideCloudStorageService(
        providerFactory: CloudProviderFactory
    ): CloudStorageService = CloudStorageService(providerFactory)

    @Provides
    @Singleton
    fun provideSyncManager(
        @ApplicationContext context: Context,
        cloudStorage: CloudStorageService,
        noteRepository: NoteRepository,
        todoRepository: TodoRepository,
        syncPreferences: SyncPreferences
    ): SyncManager = SyncManager(context, cloudStorage, noteRepository, todoRepository, syncPreferences)
}
