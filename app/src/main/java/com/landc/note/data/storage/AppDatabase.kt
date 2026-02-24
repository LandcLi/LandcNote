package com.landc.note.data.storage

import androidx.room.Database
import androidx.room.RoomDatabase
import com.landc.note.data.model.Document
import com.landc.note.data.model.NoteTaskLink
import com.landc.note.data.model.Notebook
import com.landc.note.data.model.SubTask
import com.landc.note.data.model.Task
import com.landc.note.data.model.TaskList

@Database(
    entities = [
        Notebook::class,
        Document::class,
        TaskList::class,
        Task::class,
        SubTask::class,
        NoteTaskLink::class
    ],
    version = 2,
    exportSchema = false
)
abstract class AppDatabase : RoomDatabase() {
    abstract fun notebookDao(): NotebookDao
    abstract fun documentDao(): DocumentDao
    abstract fun taskListDao(): TaskListDao
    abstract fun taskDao(): TaskDao
    abstract fun subTaskDao(): SubTaskDao
    abstract fun noteTaskLinkDao(): NoteTaskLinkDao
}
