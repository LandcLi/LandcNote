package forever.landc.note.ui.notes

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Document
import forever.landc.note.data.repository.NoteRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class NoteDetailUiState(
    val document: Document? = null,
    val title: String = "",
    val content: String = "",
    val notebookId: String? = null,
    val folderId: String? = null,
    val isLoading: Boolean = true,
    val isSaved: Boolean = false,
    val isNew: Boolean = true
)

@HiltViewModel
class NoteDetailViewModel @Inject constructor(
    private val noteRepository: NoteRepository,
    savedStateHandle: SavedStateHandle
) : ViewModel() {
    
    private val noteId: String = savedStateHandle["noteId"] ?: "new"
    
    private val _uiState = MutableStateFlow(NoteDetailUiState())
    val uiState: StateFlow<NoteDetailUiState> = _uiState.asStateFlow()
    
    fun loadNote(id: String, initialNotebookId: String? = null) {
        if (id == "new") {
            _uiState.update { 
                it.copy(
                    isLoading = false,
                    isNew = true,
                    notebookId = initialNotebookId
                )
            }
            return
        }
        
        viewModelScope.launch {
            val document = noteRepository.getDocumentByIdSuspend(id)
            document?.let {
                _uiState.update { state ->
                    state.copy(
                        document = it,
                        title = it.title,
                        content = it.content,
                        notebookId = it.notebookId,
                        folderId = it.folderId,
                        isLoading = false,
                        isNew = false
                    )
                }
            } ?: run {
                _uiState.update { it.copy(isLoading = false, isNew = true) }
            }
        }
    }
    
    fun updateTitle(title: String) {
        _uiState.update { it.copy(title = title) }
    }
    
    fun updateContent(content: String) {
        android.util.Log.d("NoteDetailViewModel", "updateContent called, content length: ${content.length}, content: $content")
        _uiState.update { it.copy(content = content) }
    }
    
    fun toggleFavorite() {
        _uiState.value.document?.let { doc ->
            viewModelScope.launch {
                noteRepository.toggleFavorite(doc)
            }
        }
    }
    
    fun save() {
        viewModelScope.launch {
            val state = _uiState.value
            android.util.Log.d("NoteDetailViewModel", "save() called - isNew: ${state.isNew}, title: ${state.title}, content length: ${state.content.length}")
            
            if (state.isNew) {
                val targetNotebookId = state.notebookId ?: run {
                    val notebooks = noteRepository.getAllNotebooks().first()
                    android.util.Log.d("NoteDetailViewModel", "Found ${notebooks.size} notebooks")
                    notebooks.firstOrNull()?.id ?: run {
                        android.util.Log.e("NoteDetailViewModel", "No notebook found, cannot save")
                        return@launch
                    }
                }
                
                android.util.Log.d("NoteDetailViewModel", "Creating document in notebook: $targetNotebookId")
                val newDoc = noteRepository.createDocument(
                    notebookId = targetNotebookId,
                    title = state.title,
                    content = state.content,
                    folderId = state.folderId
                )
                android.util.Log.d("NoteDetailViewModel", "Document created with id: ${newDoc.id}")
            } else {
                state.document?.let { doc ->
                    android.util.Log.d("NoteDetailViewModel", "Updating document: ${doc.id}")
                    noteRepository.updateDocument(
                        doc.copy(
                            title = state.title,
                            content = state.content
                        )
                    )
                } ?: android.util.Log.e("NoteDetailViewModel", "Document is null, cannot update")
            }
            
            _uiState.update { it.copy(isSaved = true) }
            android.util.Log.d("NoteDetailViewModel", "Save completed, isSaved set to true")
        }
    }
}
