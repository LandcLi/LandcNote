import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/di/injection.dart';

class NoteDetailPage extends StatefulWidget {
  final String? documentId;
  final String? notebookId;

  const NoteDetailPage({
    super.key,
    this.documentId,
    this.notebookId,
  });

  @override
  State<NoteDetailPage> createState() => _NoteDetailPageState();
}

class _NoteDetailPageState extends State<NoteDetailPage> {
  final _titleController = TextEditingController();
  final _contentController = TextEditingController();
  Document? _document;
  bool _isEditing = false;
  bool _hasChanges = false;

  @override
  void initState() {
    super.initState();
    _loadDocument();
  }

  void _loadDocument() {
    locator.init();
    if (widget.documentId != null && widget.documentId != 'new') {
      _document = locator.noteService.getDocument(widget.documentId!);
      if (_document != null) {
        _titleController.text = _document!.title;
        _contentController.text = _document!.content;
        _isEditing = true;
      }
    }
    setState(() {});
  }

  @override
  void dispose() {
    _titleController.dispose();
    _contentController.dispose();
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
        body: Padding(
          padding: const EdgeInsets.all(16.0),
          child: Column(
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
              Expanded(
                child: TextField(
                  controller: _contentController,
                  decoration: const InputDecoration(
                    hintText: '开始输入...',
                    border: InputBorder.none,
                  ),
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  onChanged: (_) => setState(() => _hasChanges = true),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Future<void> _saveDocument() async {
    final title = _titleController.text.trim();
    final content = _contentController.text;

    if (title.isEmpty) return;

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
