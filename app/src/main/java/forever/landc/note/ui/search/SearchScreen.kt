package forever.landc.note.ui.search

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import forever.landc.note.R
import forever.landc.note.data.model.SearchResult
import forever.landc.note.data.model.SearchResultType
import forever.landc.note.ui.components.EmptyState
import forever.landc.note.ui.components.LoadingIndicator

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SearchScreen(
    onNoteClick: (String) -> Unit,
    onTaskClick: (String) -> Unit,
    viewModel: SearchViewModel = hiltViewModel()
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.search)) }
            )
        }
    ) { paddingValues ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(paddingValues)
        ) {
            SearchBar(
                query = uiState.query,
                onQueryChange = { viewModel.updateQuery(it) },
                onClear = { viewModel.clearSearch() },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp)
            )
            
            FilterChips(
                currentFilter = uiState.filter,
                onFilterChange = { viewModel.setFilter(it) }
            )
            
            when {
                uiState.isSearching -> {
                    LoadingIndicator(modifier = Modifier.weight(1f))
                }
                uiState.query.isBlank() -> {
                    EmptyState(
                        message = stringResource(R.string.search_hint),
                        modifier = Modifier.weight(1f)
                    )
                }
                uiState.results.isEmpty() -> {
                    EmptyState(
                        message = stringResource(R.string.no_results),
                        modifier = Modifier.weight(1f)
                    )
                }
                else -> {
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        items(
                            items = uiState.results,
                            key = { result: SearchResult -> "${result.type.name}_${result.id}" }
                        ) { result: SearchResult ->
                            SearchResultItem(
                                result = result,
                                onClick = {
                                    when (result.type) {
                                        SearchResultType.NOTE -> onNoteClick(result.id)
                                        SearchResultType.TASK -> onTaskClick(result.id)
                                    }
                                }
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SearchBar(
    query: String,
    onQueryChange: (String) -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier
) {
    OutlinedTextField(
        value = query,
        onValueChange = onQueryChange,
        modifier = modifier,
        placeholder = { Text(stringResource(R.string.search_hint)) },
        leadingIcon = {
            Icon(Icons.Default.Search, contentDescription = null)
        },
        trailingIcon = {
            if (query.isNotEmpty()) {
                IconButton(onClick = onClear) {
                    Icon(Icons.Default.Close, contentDescription = "清除")
                }
            }
        },
        singleLine = true,
        shape = MaterialTheme.shapes.large
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FilterChips(
    currentFilter: SearchFilter,
    onFilterChange: (SearchFilter) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        FilterChip(
            selected = currentFilter == SearchFilter.ALL,
            onClick = { onFilterChange(SearchFilter.ALL) },
            label = { Text("全部") }
        )
        
        FilterChip(
            selected = currentFilter == SearchFilter.NOTES,
            onClick = { onFilterChange(SearchFilter.NOTES) },
            label = { Text(stringResource(R.string.notes)) }
        )
        
        FilterChip(
            selected = currentFilter == SearchFilter.TASKS,
            onClick = { onFilterChange(SearchFilter.TASKS) },
            label = { Text(stringResource(R.string.todos)) }
        )
    }
}

@Composable
private fun SearchResultItem(
    result: SearchResult,
    onClick: () -> Unit
) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
        elevation = CardDefaults.cardElevation(defaultElevation = 1.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Icon(
                imageVector = when (result.type) {
                    SearchResultType.NOTE -> Icons.Default.Description
                    SearchResultType.TASK -> Icons.Default.CheckCircle
                },
                contentDescription = null,
                tint = when (result.type) {
                    SearchResultType.NOTE -> MaterialTheme.colorScheme.primary
                    SearchResultType.TASK -> MaterialTheme.colorScheme.tertiary
                },
                modifier = Modifier.size(24.dp)
            )
            
            Spacer(modifier = Modifier.width(12.dp))
            
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = result.title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                
                if (result.preview.isNotEmpty()) {
                    Spacer(modifier = Modifier.height(4.dp))
                    Text(
                        text = result.preview,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            
            Surface(
                shape = MaterialTheme.shapes.small,
                color = when (result.type) {
                    SearchResultType.NOTE -> MaterialTheme.colorScheme.primaryContainer
                    SearchResultType.TASK -> MaterialTheme.colorScheme.tertiaryContainer
                }
            ) {
                Text(
                    text = when (result.type) {
                        SearchResultType.NOTE -> "笔记"
                        SearchResultType.TASK -> "待办"
                    },
                    style = MaterialTheme.typography.labelSmall,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                )
            }
        }
    }
}
