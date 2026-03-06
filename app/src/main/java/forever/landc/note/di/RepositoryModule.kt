package forever.landc.note.di

import forever.landc.note.data.repository.NoteRepository
import forever.landc.note.data.repository.SearchRepository
import forever.landc.note.data.repository.TodoRepository
import forever.landc.note.data.storage.DocumentDao
import forever.landc.note.data.storage.FolderDao
import forever.landc.note.data.storage.TaskDao
import forever.landc.note.data.storage.TaskListDao
import forever.landc.note.data.storage.NotebookDao
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object RepositoryModule {
    
    @Provides
    @Singleton
    fun provideNoteRepository(
        notebookDao: NotebookDao,
        documentDao: DocumentDao,
        folderDao: FolderDao
    ): NoteRepository = NoteRepository(notebookDao, documentDao, folderDao)
    
    @Provides
    @Singleton
    fun provideTodoRepository(
        taskDao: TaskDao,
        taskListDao: TaskListDao
    ): TodoRepository = TodoRepository(taskDao, taskListDao)
    
    @Provides
    @Singleton
    fun provideSearchRepository(
        documentDao: DocumentDao,
        taskDao: TaskDao
    ): SearchRepository = SearchRepository(documentDao, taskDao)
}
