package forever.landc.note.data.storage

import androidx.room.Database
import androidx.room.RoomDatabase
import androidx.room.TypeConverters
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Folder
import forever.landc.note.data.model.NoteTaskLink
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.model.SubTask
import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList

@Database(
    entities = [
        Notebook::class,
        Document::class,
        Folder::class,
        TaskList::class,
        Task::class,
        SubTask::class,
        NoteTaskLink::class
    ],
    version = 1,
    exportSchema = false
)
@TypeConverters(Converters::class)
abstract class AppDatabase : RoomDatabase() {
    abstract fun notebookDao(): NotebookDao
    abstract fun documentDao(): DocumentDao
    abstract fun folderDao(): FolderDao
    abstract fun taskListDao(): TaskListDao
    abstract fun taskDao(): TaskDao
    abstract fun subTaskDao(): SubTaskDao
    abstract fun noteTaskLinkDao(): NoteTaskLinkDao
}
