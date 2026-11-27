import 'dart:convert';
import 'package:flutter/material.dart';
import 'package:flutter_quill/flutter_quill.dart' as quill;
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/core/utils/core_error.dart';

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
          // 保存完再退：否则用户按了返回、内容存进去了、页面却还停着，
          // 会以为没保存而再点一次。
          if (mounted) Navigator.pop(context);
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

    final contentJson = _quillController.document.toDelta().toJson();
    final content = jsonEncode(contentJson);

    // 标题可以留空：此时由 core 按正文首行自动命名。
    // 早先这里 `if (title.isEmpty) return;` 直接静默放弃保存，
    // 用户写满三行正文、按返回，结果什么都没存进去，也收不到任何提示。
    Document saved;
    try {
      if (_isEditing && _document != null) {
        saved = await locator.noteService.saveDocumentWithContent(
          id: _document!.id,
          title: title,
          content: content,
        );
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

        saved = await locator.noteService.createDocument(
          notebookId: notebookId,
          title: title,
          content: content,
          folderId: widget.folderId,
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(coreErrorMessage(e))),
        );
      }
      return;
    }

    _document = saved;
    _isEditing = true;
    // 标题可能是 core 自动补的，回填到输入框，否则用户不知道这篇被命名成了什么
    if (_titleController.text.trim() != saved.title) {
      _titleController.text = saved.title;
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
