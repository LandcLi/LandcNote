package com.landc.note.ui.notes

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.halilibo.richtext.commonmark.CommonmarkAstNodeParser
import com.halilibo.richtext.commonmark.MarkdownParseOptions
import com.halilibo.richtext.markdown.BasicMarkdown
import com.halilibo.richtext.ui.RichTextStyle
import com.halilibo.richtext.ui.material3.RichText

@Composable
fun MarkdownPreview(
    content: String,
    modifier: Modifier = Modifier
) {
    val parser = remember { 
        CommonmarkAstNodeParser(MarkdownParseOptions.Default) 
    }
    
    val astNode = remember(content) {
        parser.parse(content)
    }
    
    RichText(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        style = RichTextStyle()
    ) {
        BasicMarkdown(astNode)
    }
}

@Composable
fun MarkdownEditor(
    content: String,
    onContentChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    var previewMode by remember { mutableStateOf(false) }
    
    Column(modifier = modifier) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            FilterChip(
                selected = !previewMode,
                onClick = { previewMode = false },
                label = { Text("编辑") }
            )
            FilterChip(
                selected = previewMode,
                onClick = { previewMode = true },
                label = { Text("预览") }
            )
        }
        
        if (previewMode) {
            MarkdownPreview(
                content = content,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
            )
        } else {
            OutlinedTextField(
                value = content,
                onValueChange = onContentChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .padding(16.dp),
                enabled = enabled,
                placeholder = { Text("支持Markdown格式...") },
                minLines = 10
            )
        }
    }
}
