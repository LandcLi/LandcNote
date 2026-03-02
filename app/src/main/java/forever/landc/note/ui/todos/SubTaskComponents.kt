package forever.landc.note.ui.todos

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import forever.landc.note.data.model.SubTask

@Composable
fun SubTaskList(
    subTasks: List<SubTask>,
    onToggleComplete: (SubTask) -> Unit,
    onDelete: (SubTask) -> Unit,
    onAdd: (String) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    var newSubTaskTitle by remember { mutableStateOf("") }
    
    Column(modifier = modifier) {
        Text(
            text = "子任务",
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
        
        Spacer(modifier = Modifier.height(8.dp))
        
        LazyColumn(
            modifier = Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            items(subTasks) { subTask ->
                SubTaskItem(
                    subTask = subTask,
                    onToggleComplete = { onToggleComplete(subTask) },
                    onDelete = { onDelete(subTask) },
                    enabled = enabled
                )
            }
            
            if (enabled) {
                item {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        OutlinedTextField(
                            value = newSubTaskTitle,
                            onValueChange = { newSubTaskTitle = it },
                            modifier = Modifier.weight(1f),
                            placeholder = { Text("添加子任务") },
                            singleLine = true
                        )
                        
                        Spacer(modifier = Modifier.width(8.dp))
                        
                        IconButton(
                            onClick = {
                                if (newSubTaskTitle.isNotBlank()) {
                                    onAdd(newSubTaskTitle.trim())
                                    newSubTaskTitle = ""
                                }
                            },
                            enabled = newSubTaskTitle.isNotBlank()
                        ) {
                            Icon(Icons.Default.Add, contentDescription = "添加")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SubTaskItem(
    subTask: SubTask,
    onToggleComplete: () -> Unit,
    onDelete: () -> Unit,
    enabled: Boolean
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Checkbox(
            checked = subTask.isCompleted,
            onCheckedChange = { onToggleComplete() },
            enabled = enabled
        )
        
        Text(
            text = subTask.title,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.weight(1f),
            color = if (subTask.isCompleted) 
                MaterialTheme.colorScheme.onSurfaceVariant 
            else 
                MaterialTheme.colorScheme.onSurface
        )
        
        if (enabled) {
            IconButton(
                onClick = onDelete,
                modifier = Modifier.size(36.dp)
            ) {
                Icon(
                    Icons.Default.Close,
                    contentDescription = "删除",
                    modifier = Modifier.size(18.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }
    }
}

@Composable
fun SubTaskProgress(
    completed: Int,
    total: Int,
    modifier: Modifier = Modifier
) {
    if (total == 0) return
    
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        LinearProgressIndicator(
            progress = completed.toFloat() / total.toFloat(),
            modifier = Modifier
                .weight(1f)
                .height(4.dp),
        )
        
        Text(
            text = "$completed/$total",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant
        )
    }
}
