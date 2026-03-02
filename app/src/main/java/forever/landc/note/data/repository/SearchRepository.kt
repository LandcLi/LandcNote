package forever.landc.note.data.repository

import forever.landc.note.data.model.SearchResult
import forever.landc.note.data.model.SearchResultType
import forever.landc.note.data.storage.DocumentDao
import forever.landc.note.data.storage.TaskDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flow
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class SearchRepository @Inject constructor(
    private val documentDao: DocumentDao,
    private val taskDao: TaskDao
) {
    fun search(query: String): Flow<List<SearchResult>> {
        if (query.isBlank()) {
            return flow { emit(emptyList()) }
        }
        
        return combine(
            searchNotes(query),
            searchTasks(query)
        ) { notes, tasks ->
            (notes + tasks).sortedByDescending { it.updatedAt }
        }
    }
    
    private fun searchNotes(query: String): Flow<List<SearchResult>> {
        return flow {
            documentDao.search(query).collect { documents ->
                val results = documents.map { doc ->
                    SearchResult(
                        id = doc.id,
                        type = SearchResultType.NOTE,
                        title = doc.title,
                        preview = doc.getPreview(80),
                        updatedAt = doc.updatedAt
                    )
                }
                emit(results)
            }
        }
    }
    
    private fun searchTasks(query: String): Flow<List<SearchResult>> {
        return flow {
            taskDao.search(query).collect { tasks ->
                val results = tasks.map { task ->
                    SearchResult(
                        id = task.id,
                        type = SearchResultType.TASK,
                        title = task.title,
                        preview = task.description.take(80) + if (task.description.length > 80) "..." else "",
                        updatedAt = task.updatedAt
                    )
                }
                emit(results)
            }
        }
    }
}
