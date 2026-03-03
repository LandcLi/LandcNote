package forever.landc.note.ui.notes

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import forever.landc.note.R
import forever.landc.note.data.model.DocumentType

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DocumentEditor(
    content: String,
    onContentChange: (String) -> Unit,
    documentType: DocumentType,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    when (documentType) {
        DocumentType.MARKDOWN -> {
            MarkdownEditor(
                content = content,
                onContentChange = onContentChange,
                modifier = modifier,
                enabled = enabled
            )
        }
        DocumentType.RICH_TEXT -> {
            RichTextEditor(
                content = content,
                onContentChange = onContentChange,
                modifier = modifier,
                enabled = enabled
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DocumentTypeSelector(
    selectedType: DocumentType,
    onTypeSelected: (DocumentType) -> Unit,
    modifier: Modifier = Modifier
) {
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        FilterChip(
            selected = selectedType == DocumentType.MARKDOWN,
            onClick = { onTypeSelected(DocumentType.MARKDOWN) },
            label = { Text("Markdown") },
            leadingIcon = {
                if (selectedType == DocumentType.MARKDOWN) {
                    Icon(Icons.Default.Check, contentDescription = null, modifier = Modifier.size(18.dp))
                } else {
                    Icon(Icons.Default.Code, contentDescription = null, modifier = Modifier.size(18.dp))
                }
            }
        )
        
        FilterChip(
            selected = selectedType == DocumentType.RICH_TEXT,
            onClick = { onTypeSelected(DocumentType.RICH_TEXT) },
            label = { Text("富文本") },
            leadingIcon = {
                if (selectedType == DocumentType.RICH_TEXT) {
                    Icon(Icons.Default.Check, contentDescription = null, modifier = Modifier.size(18.dp))
                } else {
                    Icon(Icons.Default.TextFields, contentDescription = null, modifier = Modifier.size(18.dp))
                }
            }
        )
    }
}
