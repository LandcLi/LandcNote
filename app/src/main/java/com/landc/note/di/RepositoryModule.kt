package com.landc.note.di

import com.landc.note.data.repository.NoteRepository
import com.landc.note.data.repository.SearchRepository
import com.landc.note.data.repository.TodoRepository
import com.landc.note.data.storage.DocumentDao
import com.landc.note.data.storage.TaskDao
import com.landc.note.data.storage.TaskListDao
import com.landc.note.data.storage.NotebookDao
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
        documentDao: DocumentDao
    ): NoteRepository = NoteRepository(notebookDao, documentDao)
    
    @Provides
    @Singleton
    fun provideTodoRepository(
        taskListDao: TaskListDao,
        taskDao: TaskDao
    ): TodoRepository = TodoRepository(taskListDao, taskDao)
    
    @Provides
    @Singleton
    fun provideSearchRepository(
        documentDao: DocumentDao,
        taskDao: TaskDao
    ): SearchRepository = SearchRepository(documentDao, taskDao)
}
