package com.landc.note.data.repository

import com.landc.note.data.model.SearchResult
import com.landc.note.data.model.SearchResultType
import com.landc.note.data.storage.DocumentDao
import com.landc.note.data.storage.TaskDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class SearchRepository @Inject constructor(
    private val documentDao: DocumentDao,
    private val taskDao: TaskDao
) {
    fun search(query: String): Flow<List<SearchResult>> {
        val documentsFlow = documentDao.search(query)
        val tasksFlow = taskDao.search(query)
        
        return combine(documentsFlow, tasksFlow) { documents, tasks ->
            val results = mutableListOf<SearchResult>()
            
            documents.forEach { doc ->
                results.add(
                    SearchResult(
                        id = doc.id,
                        type = SearchResultType.NOTE,
                        title = doc.title,
                        preview = doc.getPreview(80),
                        updatedAt = doc.updatedAt
                    )
                )
            }
            
            tasks.forEach { task ->
                results.add(
                    SearchResult(
                        id = task.id,
                        type = SearchResultType.TASK,
                        title = task.title,
                        preview = task.description.take(80) + if (task.description.length > 80) "..." else "",
                        updatedAt = task.updatedAt
                    )
                )
            }
            
            results.sortedByDescending { it.updatedAt }
        }
    }
    
    fun searchNotes(query: String): Flow<List<SearchResult>> {
        return documentDao.search(query).collect { documents ->
            documents.map { doc ->
                SearchResult(
                    id = doc.id,
                    type = SearchResultType.NOTE,
                    title = doc.title,
                    preview = doc.getPreview(80),
                    updatedAt = doc.updatedAt
                )
            }
        }.let { 
            kotlinx.coroutines.flow.flowOf(emptyList()) 
        }
    }
}
