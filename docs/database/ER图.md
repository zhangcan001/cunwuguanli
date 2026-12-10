# 数据库 ER 图

按业务域切分以便查阅。跨域目标会在引用方图中重复出现。关系标签使用引用表的外键字段名，复合外键以加号分隔。下方归属关系由触发器约束。

## 人口档案与字典

```mermaid
erDiagram
    residents
    import_batches o|..o{ residents : "source_import_batch_id"
    resident_archive_sequence
    resident_archive_aliases
    residents ||..o{ resident_archive_aliases : "resident_id"
    households
    import_batches o|..o{ households : "source_import_batch_id"
    household_members
    households ||..o{ household_members : "household_id"
    residents ||..o{ household_members : "resident_id"
    resident_events
    import_batches o|..o{ resident_events : "source_import_batch_id"
    residents ||..o{ resident_events : "resident_id"
    household_events
    households o|..o{ household_events : "new_household_id"
    households o|..o{ household_events : "old_household_id"
    import_batches o|..o{ household_events : "source_import_batch_id"
    household_event_members
    household_events ||..o{ household_event_members : "event_id"
    household_members o|..o{ household_event_members : "new_membership_id+resident_id"
    household_members o|..o{ household_event_members : "old_membership_id+resident_id"
    residents ||..o{ household_event_members : "resident_id"
    dict_categories
    dict_items
    dict_categories ||..o{ dict_items : "category_id"
```

## 民政、党员、妇联与选民

```mermaid
erDiagram
    civil_affairs_cases
    households o|..o{ civil_affairs_cases : "household_id"
    import_batches o|..o{ civil_affairs_cases : "source_import_batch_id"
    residents o|..o{ civil_affairs_cases : "resident_id"
    civil_affairs_reviews
    civil_affairs_cases ||..o{ civil_affairs_reviews : "case_id"
    import_batches o|..o{ civil_affairs_reviews : "source_import_batch_id"
    civil_affairs_support_records
    civil_affairs_cases ||..o{ civil_affairs_support_records : "case_id"
    import_batches o|..o{ civil_affairs_support_records : "source_import_batch_id"
    party_branches
    import_batches o|..o{ party_branches : "source_import_batch_id"
    party_branches o|..o{ party_branches : "parent_branch_id"
    party_profiles
    import_batches o|..o{ party_profiles : "source_import_batch_id"
    party_branches o|..o{ party_profiles : "branch_id"
    residents ||..o| party_profiles : "resident_id"
    party_fee_records
    import_batches o|..o{ party_fee_records : "source_import_batch_id"
    residents ||..o{ party_fee_records : "resident_id"
    party_activities
    import_batches o|..o{ party_activities : "source_import_batch_id"
    party_activity_members
    import_batches o|..o{ party_activity_members : "source_import_batch_id"
    party_activities ||..o{ party_activity_members : "activity_id"
    residents ||..o{ party_activity_members : "resident_id"
    women_org_members
    import_batches o|..o{ women_org_members : "source_import_batch_id"
    residents ||..o{ women_org_members : "resident_id"
    women_service_records
    households o|..o{ women_service_records : "household_id"
    import_batches o|..o{ women_service_records : "source_import_batch_id"
    mediation_cases o|..o{ women_service_records : "mediation_case_id"
    residents o|..o{ women_service_records : "resident_id"
    women_activities
    import_batches o|..o{ women_activities : "source_import_batch_id"
    women_activity_members
    import_batches o|..o{ women_activity_members : "source_import_batch_id"
    residents ||..o{ women_activity_members : "resident_id"
    women_activities ||..o{ women_activity_members : "activity_id"
    election_batches
    import_batches o|..o{ election_batches : "source_import_batch_id"
    voter_registrations
    election_batches ||..o{ voter_registrations : "batch_id"
    import_batches o|..o{ voter_registrations : "source_import_batch_id"
    residents ||..o{ voter_registrations : "resident_id"
    voter_review_records
    import_batches o|..o{ voter_review_records : "source_import_batch_id"
    voter_registrations ||..o{ voter_review_records : "registration_id"
```

## 土地、集体三资、计生卫生与收缴

```mermaid
erDiagram
    land_parcels
    import_batches o|..o{ land_parcels : "source_import_batch_id"
    land_contracts
    households o|..o{ land_contracts : "household_id"
    import_batches o|..o{ land_contracts : "source_import_batch_id"
    land_parcels ||..o{ land_contracts : "parcel_id"
    residents o|..o{ land_contracts : "resident_id"
    homestead_records
    households o|..o{ homestead_records : "household_id"
    import_batches o|..o{ homestead_records : "source_import_batch_id"
    residents o|..o{ homestead_records : "resident_id"
    collective_fund_records
    import_batches o|..o{ collective_fund_records : "source_import_batch_id"
    residents o|..o{ collective_fund_records : "handled_by_resident_id"
    collective_vouchers
    collective_assets
    import_batches o|..o{ collective_assets : "source_import_batch_id"
    collective_resources
    import_batches o|..o{ collective_resources : "source_import_batch_id"
    collective_contracts
    import_batches o|..o{ collective_contracts : "source_import_batch_id"
    collective_contract_links
    collective_assets o|..o{ collective_contract_links : "asset_id"
    collective_contracts ||..o{ collective_contract_links : "contract_id"
    collective_resources o|..o{ collective_contract_links : "resource_id"
    family_service_records
    households o|..o{ family_service_records : "household_id"
    import_batches o|..o{ family_service_records : "source_import_batch_id"
    residents o|..o{ family_service_records : "resident_id"
    health_service_records
    import_batches o|..o{ health_service_records : "source_import_batch_id"
    residents ||..o{ health_service_records : "resident_id"
    collection_projects
    import_batches o|..o{ collection_projects : "source_import_batch_id"
    collection_records
    collection_projects ||..o{ collection_records : "project_id+subject_type"
    households o|..o{ collection_records : "household_id"
    import_batches o|..o{ collection_records : "source_import_batch_id"
    residents o|..o{ collection_records : "resident_id"
```

## 治理、工程、会议与公开

```mermaid
erDiagram
    governance_areas
    import_batches o|..o{ governance_areas : "source_import_batch_id"
    residents o|..o{ governance_areas : "responsible_resident_id"
    governance_events
    governance_areas o|..o{ governance_events : "area_id"
    import_batches o|..o{ governance_events : "source_import_batch_id"
    residents o|..o{ governance_events : "responsible_resident_id"
    governance_event_updates
    governance_events ||..o{ governance_event_updates : "event_id"
    import_batches o|..o{ governance_event_updates : "source_import_batch_id"
    visit_records
    households o|..o{ visit_records : "household_id"
    import_batches o|..o{ visit_records : "source_import_batch_id"
    residents o|..o{ visit_records : "resident_id"
    residents o|..o{ visit_records : "visitor_resident_id"
    mediation_cases
    governance_events o|..o{ mediation_cases : "governance_event_id"
    import_batches o|..o{ mediation_cases : "source_import_batch_id"
    mediation_participants
    import_batches o|..o{ mediation_participants : "source_import_batch_id"
    mediation_cases ||..o{ mediation_participants : "case_id"
    residents o|..o{ mediation_participants : "resident_id"
    mediation_actions
    import_batches o|..o{ mediation_actions : "source_import_batch_id"
    mediation_cases ||..o{ mediation_actions : "case_id"
    engineering_projects
    import_batches o|..o{ engineering_projects : "source_import_batch_id"
    meeting_records
    import_batches o|..o{ meeting_records : "source_import_batch_id"
    meeting_participants
    import_batches o|..o{ meeting_participants : "source_import_batch_id"
    meeting_records ||..o{ meeting_participants : "meeting_id"
    residents ||..o{ meeting_participants : "resident_id"
    public_records
    import_batches o|..o{ public_records : "source_import_batch_id"
    meeting_records o|..o{ public_records : "meeting_id"
```

## 综合办公与系统

```mermaid
erDiagram
    attachments
    import_batches
    import_field_mappings
    import_batch_changes
    import_batches ||..o{ import_batch_changes : "batch_id"
    import_batch_reviews
    import_batches ||..o| import_batch_reviews : "batch_id"
    import_batch_issues
    import_batch_reviews ||..o{ import_batch_issues : "batch_id"
    import_batches o|..o{ import_batch_issues : "resolved_by"
    document_templates
    attachments ||..o{ document_templates : "template_attachment_id"
    generated_documents
    document_templates ||..o{ generated_documents : "template_id"
    households o|..o{ generated_documents : "household_id"
    residents o|..o{ generated_documents : "resident_id"
    generated_document_outputs
    attachments ||..o| generated_document_outputs : "attachment_id"
    generated_documents ||..o{ generated_document_outputs : "document_id"
    custom_ledger_templates
    custom_ledger_fields
    custom_ledger_templates ||..o{ custom_ledger_fields : "template_id"
    custom_ledger_records
    custom_ledger_templates ||..o{ custom_ledger_records : "template_id"
    households o|..o{ custom_ledger_records : "household_id"
    import_batches o|..o{ custom_ledger_records : "source_import_batch_id"
    residents o|..o{ custom_ledger_records : "resident_id"
    custom_ledger_values
    attachments o|..o{ custom_ledger_values : "attachment_id"
    custom_ledger_fields ||..o{ custom_ledger_values : "field_id+template_id+field_type"
    custom_ledger_records ||..o{ custom_ledger_values : "record_id+template_id"
    reminders
    operation_logs
    import_batches o|..o{ operation_logs : "import_batch_id"
    backup_history
    app_settings
    print_jobs
    attachments o|..o{ print_jobs : "source_attachment_id"
    schema_migrations
```

## 附件归属

其中一个主要归属可为空，归属记录可拥有多份附件。插入和换绑时检查目标存在，硬删除受限制。

```mermaid
erDiagram
    civil_affairs_cases o|..o{ attachments : "owner_id"
    civil_affairs_reviews o|..o{ attachments : "owner_id"
    civil_affairs_support_records o|..o{ attachments : "owner_id"
    collection_records o|..o{ attachments : "owner_id"
    collective_assets o|..o{ attachments : "owner_id"
    collective_contracts o|..o{ attachments : "owner_id"
    collective_fund_records o|..o{ attachments : "owner_id"
    collective_resources o|..o{ attachments : "owner_id"
    custom_ledger_records o|..o{ attachments : "owner_id"
    engineering_projects o|..o{ attachments : "owner_id"
```

```mermaid
erDiagram
    family_service_records o|..o{ attachments : "owner_id"
    governance_events o|..o{ attachments : "owner_id"
    health_service_records o|..o{ attachments : "owner_id"
    homestead_records o|..o{ attachments : "owner_id"
    household_events o|..o{ attachments : "owner_id"
    households o|..o{ attachments : "owner_id"
    land_contracts o|..o{ attachments : "owner_id"
    land_parcels o|..o{ attachments : "owner_id"
    mediation_cases o|..o{ attachments : "owner_id"
    meeting_records o|..o{ attachments : "owner_id"
```

```mermaid
erDiagram
    party_activities o|..o{ attachments : "owner_id"
    party_profiles o|..o{ attachments : "owner_id"
    public_records o|..o{ attachments : "owner_id"
    resident_events o|..o{ attachments : "owner_id"
    residents o|..o{ attachments : "owner_id"
    visit_records o|..o{ attachments : "owner_id"
    voter_review_records o|..o{ attachments : "owner_id"
    women_activities o|..o{ attachments : "owner_id"
    women_service_records o|..o{ attachments : "owner_id"
```

`import_batch_changes`、`operation_logs` 和 `reminders` 的逻辑目标用于撤销、历史留存与可选导航，由各业务服务校验，并允许审核到已归档的对象。
