package forever.landc.note.di

import android.content.Context
import androidx.room.Room
import forever.landc.note.data.storage.AppDatabase
import forever.landc.note.data.storage.DocumentDao
import forever.landc.note.data.storage.FolderDao
import forever.landc.note.data.storage.NoteTaskLinkDao
import forever.landc.note.data.storage.NotebookDao
import forever.landc.note.data.storage.SubTaskDao
import forever.landc.note.data.storage.TaskDao
import forever.landc.note.data.storage.TaskListDao
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object DatabaseModule {
    
    @Provides
    @Singleton
    fun provideDatabase(@ApplicationContext context: Context): AppDatabase {
        return Room.databaseBuilder(
            context,
            AppDatabase::class.java,
            "landc_note_db"
        )
            .fallbackToDestructiveMigration()
            .build()
    }
    
    @Provides
    fun provideNotebookDao(database: AppDatabase): NotebookDao = database.notebookDao()
    
    @Provides
    fun provideDocumentDao(database: AppDatabase): DocumentDao = database.documentDao()
    
    @Provides
    fun provideFolderDao(database: AppDatabase): FolderDao = database.folderDao()
    
    @Provides
    fun provideTaskListDao(database: AppDatabase): TaskListDao = database.taskListDao()
    
    @Provides
    fun provideTaskDao(database: AppDatabase): TaskDao = database.taskDao()
    
    @Provides
    fun provideSubTaskDao(database: AppDatabase): SubTaskDao = database.subTaskDao()
    
    @Provides
    fun provideNoteTaskLinkDao(database: AppDatabase): NoteTaskLinkDao = database.noteTaskLinkDao()
}
