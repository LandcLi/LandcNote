package forever.landc.note.ui.search

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.SearchResult
import forever.landc.note.data.model.SearchResultType
import forever.landc.note.data.repository.SearchRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

data class SearchUiState(
    val query: String = "",
    val results: List<SearchResult> = emptyList(),
    val isSearching: Boolean = false,
    val filter: SearchFilter = SearchFilter.ALL
)

enum class SearchFilter {
    ALL,
    NOTES,
    TASKS
}

@HiltViewModel
class SearchViewModel @Inject constructor(
    private val searchRepository: SearchRepository
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(SearchUiState())
    val uiState: StateFlow<SearchUiState> = _uiState.asStateFlow()
    
    fun updateQuery(query: String) {
        _uiState.update { it.copy(query = query) }
        
        if (query.isNotBlank()) {
            performSearch(query)
        } else {
            _uiState.update { it.copy(results = emptyList()) }
        }
    }
    
    fun setFilter(filter: SearchFilter) {
        _uiState.update { it.copy(filter = filter) }
        if (_uiState.value.query.isNotBlank()) {
            performSearch(_uiState.value.query)
        }
    }
    
    private fun performSearch(query: String) {
        viewModelScope.launch {
            _uiState.update { it.copy(isSearching = true) }
            
            searchRepository.search(query)
                .catch { 
                    _uiState.update { it.copy(isSearching = false, results = emptyList()) }
                }
                .collect { results ->
                    val filtered = when (_uiState.value.filter) {
                        SearchFilter.ALL -> results
                        SearchFilter.NOTES -> results.filter { it.type == SearchResultType.NOTE }
                        SearchFilter.TASKS -> results.filter { it.type == SearchResultType.TASK }
                    }
                    
                    _uiState.update { 
                        it.copy(
                            results = filtered,
                            isSearching = false
                        )
                    }
                }
        }
    }
    
    fun clearSearch() {
        _uiState.update { 
            SearchUiState() 
        }
    }
}
