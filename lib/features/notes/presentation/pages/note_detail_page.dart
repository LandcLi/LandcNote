import 'dart:convert';
import 'package:flutter/material.dart';
import 'package:flutter_quill/flutter_quill.dart' as quill;
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/di/injection.dart';

class NoteDetailPage extends StatefulWidget {
  final String? documentId;
  final String? notebookId;
  final String? folderId;

  const NoteDetailPage({
    super.key,
    this.documentId,
    this.notebookId,
    this.folderId,
  });

  @override
  State<NoteDetailPage> createState() => _NoteDetailPageState();
}

class _NoteDetailPageState extends State<NoteDetailPage> {
  final _titleController = TextEditingController();
  late quill.QuillController _quillController;
  final _focusNode = FocusNode();
  Document? _document;
  bool _isEditing = false;
  bool _hasChanges = false;

  @override
  void initState() {
    super.initState();
    _quillController = quill.QuillController.basic();
    _loadDocument();
  }

  void _loadDocument() {
    if (widget.documentId != null && widget.documentId != 'new') {
      _document = locator.noteService.getDocument(widget.documentId!);
      if (_document != null) {
        _titleController.text = _document!.title;
        _loadContent(_document!.content);
        _isEditing = true;
      }
    }
    setState(() {});
  }

  void _loadContent(String content) {
    try {
      if (content.isNotEmpty) {
        final jsonData = jsonDecode(content);
        _quillController = quill.QuillController(
          document: quill.Document.fromJson(jsonData),
          selection: const TextSelection.collapsed(offset: 0),
        );
      }
    } catch (e) {
      _quillController = quill.QuillController.basic();
      _quillController.document.insert(0, content);
    }
  }

  @override
  void dispose() {
    _titleController.dispose();
    _quillController.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: !_hasChanges,
      onPopInvokedWithResult: (didPop, result) async {
        if (!didPop && _hasChanges) {
          await _saveDocument();
        }
      },
      child: Scaffold(
        appBar: AppBar(
          title: Text(_isEditing ? '编辑笔记' : '新建笔记'),
          actions: [
            if (_isEditing)
              IconButton(
                icon: const Icon(Icons.delete_outline),
                onPressed: _deleteDocument,
              ),
            IconButton(
              icon: Icon(
                _document?.isFavorite == true ? Icons.star : Icons.star_border,
              ),
              onPressed: _toggleFavorite,
            ),
            IconButton(
              icon: const Icon(Icons.save),
              onPressed: _hasChanges ? _saveDocument : null,
            ),
          ],
        ),
        body: Column(
          children: [
            Expanded(
              child: SingleChildScrollView(
                padding: const EdgeInsets.all(16.0),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    TextField(
                      controller: _titleController,
                      decoration: const InputDecoration(
                        hintText: '标题',
                        border: InputBorder.none,
                        contentPadding: EdgeInsets.zero,
                      ),
                      style: Theme.of(context).textTheme.headlineSmall,
                      onChanged: (_) => setState(() => _hasChanges = true),
                    ),
                    const Divider(),
                    const SizedBox(height: 8),
                    SizedBox(
                      height: MediaQuery.of(context).size.height - 250,
                      child: quill.QuillEditor.basic(
                        controller: _quillController,
                        focusNode: _focusNode,
                        config: const quill.QuillEditorConfig(
                          placeholder: '开始输入...',
                          padding: EdgeInsets.zero,
                          autoFocus: false,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
            quill.QuillSimpleToolbar(
              controller: _quillController,
              config: const quill.QuillSimpleToolbarConfig(
                showAlignmentButtons: false,
                showBackgroundColorButton: false,
                showCenterAlignment: false,
                showCodeBlock: true,
                showColorButton: false,
                showDirection: false,
                showFontFamily: false,
                showFontSize: false,
                showHeaderStyle: true,
                showIndent: false,
                showInlineCode: true,
                showJustifyAlignment: false,
                showLeftAlignment: false,
                showLink: true,
                showListCheck: true,
                showListBullets: true,
                showListNumbers: true,
                showQuote: true,
                showRedo: true,
                showRightAlignment: false,
                showSearchButton: false,
                showSmallButton: false,
                showStrikeThrough: true,
                showSubscript: false,
                showSuperscript: false,
                showUnderLineButton: true,
                showUndo: true,
                multiRowsDisplay: false,
                toolbarIconAlignment: WrapAlignment.center,
                toolbarIconCrossAlignment: WrapCrossAlignment.center,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Future<void> _saveDocument() async {
    final title = _titleController.text.trim();
    if (title.isEmpty) return;

    final contentJson = _quillController.document.toDelta().toJson();
    final content = jsonEncode(contentJson);

    if (_isEditing && _document != null) {
      _document = _document!.copyWith(
        title: title,
        content: content,
        updatedAt: DateTime.now(),
      );
      await locator.noteService.updateDocument(_document!);
    } else {
      final notebookId =
          widget.notebookId ?? locator.noteService.notebooks.firstOrNull?.id;

      if (notebookId == null) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(content: Text('请先创建笔记本')),
          );
        }
        return;
      }

      _document = await locator.noteService.createDocument(
        notebookId: notebookId,
        title: title,
        content: content,
        folderId: widget.folderId,
      );
      _isEditing = true;
    }

    setState(() => _hasChanges = false);

    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('已保存')),
      );
    }
  }

  Future<void> _deleteDocument() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('确认删除'),
        content: const Text('确定要删除这篇笔记吗？'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('删除', style: TextStyle(color: Colors.red)),
          ),
        ],
      ),
    );

    if (confirmed == true && _document != null) {
      await locator.noteService.deleteDocument(_document!.id);
      if (mounted) {
        Navigator.pop(context);
      }
    }
  }

  Future<void> _toggleFavorite() async {
    if (_document != null) {
      _document = _document!.copyWith(isFavorite: !_document!.isFavorite);
      await locator.noteService.updateDocument(_document!);
      setState(() {});
    }
  }
}
