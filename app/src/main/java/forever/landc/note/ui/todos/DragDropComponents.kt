package forever.landc.note.ui.todos

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import forever.landc.note.data.model.Task

interface DraggableItem {
    val id: String
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun <T : DraggableItem> DraggableLazyColumn(
    items: List<T>,
    key: (T) -> String,
    onMove: (fromIndex: Int, toIndex: Int) -> Unit,
    itemContent: @Composable LazyItemScope.(item: T, isDragging: Boolean) -> Unit,
    modifier: Modifier = Modifier,
    state: LazyListState = rememberLazyListState()
) {
    val dragDropState = rememberDragDropState(
        lazyListState = state,
        onMove = onMove
    )
    
    androidx.compose.foundation.lazy.LazyColumn(
        modifier = modifier.dragDropContainer(dragDropState),
        state = state,
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        items(
            items = items,
            key = { key(it) }
        ) { item ->
            val isDragging = dragDropState.draggingItemKey == key(item)
            itemContent(item, isDragging)
        }
    }
}

@Composable
fun DragHandle(
    modifier: Modifier = Modifier,
    isDragging: Boolean = false
) {
    val elevation by animateDpAsState(
        targetValue = if (isDragging) 8.dp else 0.dp,
        label = "elevation"
    )
    
    Icon(
        imageVector = Icons.Default.DragHandle,
        contentDescription = "拖拽排序",
        modifier = modifier
            .shadow(elevation)
            .padding(8.dp),
        tint = MaterialTheme.colorScheme.onSurfaceVariant
    )
}

@Composable
fun rememberDragDropState(
    lazyListState: LazyListState,
    onMove: (Int, Int) -> Unit
): DragDropState {
    return remember { DragDropState(lazyListState, onMove) }
}

class DragDropState(
    val lazyListState: LazyListState,
    val onMove: (Int, Int) -> Unit
) {
    var draggingItemKey: String? by mutableStateOf(null)
        private set
    
    var draggingItemIndex: Int by mutableStateOf(-1)
        private set
    
    fun onDragStart(key: String) {
        draggingItemKey = key
        draggingItemIndex = lazyListState.layoutInfo.keyToIndex(key)
    }
    
    fun onDragEnd() {
        draggingItemKey = null
        draggingItemIndex = -1
    }
    
    fun onDragMove(offset: Int) {
        val currentIndex = draggingItemIndex
        if (currentIndex == -1) return
        
        val newIndex = calculateNewIndex(offset)
        if (newIndex != currentIndex && newIndex >= 0) {
            onMove(currentIndex, newIndex)
            draggingItemIndex = newIndex
        }
    }
    
    private fun calculateNewIndex(offset: Int): Int {
        val layoutInfo = lazyListState.layoutInfo
        if (layoutInfo.totalItemsCount == 0) return -1
        
        val currentIndex = draggingItemIndex
        if (currentIndex == -1) return -1
        
        val itemHeight = layoutInfo.visibleItemsInfo.firstOrNull()?.size ?: return -1
        val delta = offset / itemHeight
        
        return (currentIndex + delta).coerceIn(0, layoutInfo.totalItemsCount - 1)
    }
    
    private fun LazyListLayoutInfo.keyToIndex(key: Any): Int {
        return visibleItemsInfo.firstOrNull { it.key == key }?.index ?: -1
    }
}

private fun Modifier.dragDropContainer(state: DragDropState): Modifier {
    return this
}
