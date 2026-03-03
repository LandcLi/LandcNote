package forever.landc.note.ui.notes

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.DocumentType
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
    val tags: List<String> = emptyList(),
    val documentType: DocumentType = DocumentType.MARKDOWN,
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
    
    fun loadNote(id: String) {
        if (id == "new") {
            _uiState.update { 
                it.copy(
                    isLoading = false,
                    isNew = true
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
                        tags = it.tags,
                        documentType = it.documentType,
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
        _uiState.update { it.copy(content = content) }
    }
    
    fun updateTags(tags: List<String>) {
        _uiState.update { it.copy(tags = tags) }
    }

    fun updateDocumentType(type: DocumentType) {
        _uiState.update { it.copy(documentType = type) }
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
            
            if (state.isNew) {
                val notebooks = noteRepository.getAllNotebooks().first()
                val notebook = notebooks.firstOrNull() ?: return@launch
                
                noteRepository.createDocument(
                    notebookId = notebook.id,
                    title = state.title,
                    content = state.content,
                    documentType = state.documentType,
                    tags = state.tags
                )
            } else {
                state.document?.let { doc ->
                    noteRepository.updateDocument(
                        doc.copy(
                            title = state.title,
                            content = state.content,
                            documentType = state.documentType,
                            tags = state.tags
                        )
                    )
                }
            }
            
            _uiState.update { it.copy(isSaved = true) }
        }
    }
}
