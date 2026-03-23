class SyncConfig {
  final String endpoint;
  final String bucket;
  final String? accessKey;
  final String? secretKey;
  final String? region;
  final bool isEnabled;

  SyncConfig({
    required this.endpoint,
    required this.bucket,
    this.accessKey,
    this.secretKey,
    this.region,
    this.isEnabled = false,
  });

  Map<String, dynamic> toJson() {
    return {
      'endpoint': endpoint,
      'bucket': bucket,
      'accessKey': accessKey,
      'secretKey': secretKey,
      'region': region,
      'isEnabled': isEnabled,
    };
  }

  factory SyncConfig.fromJson(Map<String, dynamic> json) {
    return SyncConfig(
      endpoint: json['endpoint'] as String? ?? '',
      bucket: json['bucket'] as String? ?? '',
      accessKey: json['accessKey'] as String?,
      secretKey: json['secretKey'] as String?,
      region: json['region'] as String?,
      isEnabled: json['isEnabled'] as bool? ?? false,
    );
  }

  SyncConfig copyWith({
    String? endpoint,
    String? bucket,
    String? accessKey,
    String? secretKey,
    String? region,
    bool? isEnabled,
  }) {
    return SyncConfig(
      endpoint: endpoint ?? this.endpoint,
      bucket: bucket ?? this.bucket,
      accessKey: accessKey ?? this.accessKey,
      secretKey: secretKey ?? this.secretKey,
      region: region ?? this.region,
      isEnabled: isEnabled ?? this.isEnabled,
    );
  }
}

class SyncService {
  SyncConfig? _config;
  DateTime? _lastSync;
  bool _isSyncing = false;

  SyncConfig? get config => _config;
  DateTime? get lastSync => _lastSync;
  bool get isSyncing => _isSyncing;

  void saveConfig(SyncConfig config) {
    _config = config;
  }

  bool testConnection() {
    if (_config == null || !_config!.isEnabled) return false;
    return true;
  }

  Future<void> sync() async {
    if (_config == null || !_config!.isEnabled || _isSyncing) return;

    _isSyncing = true;
    try {
      await Future.delayed(const Duration(seconds: 1));
      _lastSync = DateTime.now();
    } finally {
      _isSyncing = false;
    }
  }

  Future<void> uploadData(String path, String data) async {
    if (_config == null || !_config!.isEnabled) return;
  }

  Future<String?> downloadData(String path) async {
    if (_config == null || !_config!.isEnabled) return null;
    return null;
  }
}
