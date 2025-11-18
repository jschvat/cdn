// @generated automatically by Diesel CLI.

diesel::table! {
    file_access_logs (id) {
        id -> Int8,
        file_id -> Int4,
        user_id -> Nullable<Int4>,
        access_type -> Text,
        bytes_served -> Int8,
        ip_address -> Nullable<Text>,
        user_agent -> Nullable<Text>,
        referer -> Nullable<Text>,
        accessed_at -> Timestamptz,
    }
}

diesel::table! {
    file_locations (id) {
        id -> Int4,
        file_checksum -> Varchar,
        storage_node_url -> Varchar,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    files (id) {
        id -> Int4,
        filename -> Varchar,
        filepath -> Varchar,
        checksum -> Varchar,
        uploaded_at -> Timestamptz,
        thumbnail_filepath -> Nullable<Varchar>,
        web_optimized_filepath -> Nullable<Varchar>,
        compressed_filepath -> Nullable<Varchar>,
        owner_user_id -> Nullable<Int4>,
        visibility -> Int2,
        view_count -> Int8,
        download_count -> Int8,
        total_bytes_served -> Int8,
        #[max_length = 255]
        content_type -> Nullable<Varchar>,
        file_size -> Nullable<Int8>,
    }
}

diesel::table! {
    image_variants (id) {
        id -> Int4,
        file_id -> Int4,
        kind -> Varchar,
        label -> Varchar,
        filepath -> Varchar,
        width -> Int4,
        height -> Int4,
        mime -> Varchar,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    refresh_tokens (id) {
        id -> Int4,
        user_id -> Int4,
        token_hash -> Varchar,
        user_agent -> Nullable<Varchar>,
        created_at -> Timestamptz,
        expires_at -> Timestamptz,
        revoked_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    short_links (id) {
        id -> Int4,
        slug -> Varchar,
        file_id -> Nullable<Int4>,
        variant_id -> Nullable<Int4>,
        expires_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    storage_nodes (id) {
        id -> Int4,
        url -> Text,
        name -> Nullable<Text>,
        is_healthy -> Bool,
        last_health_check -> Nullable<Timestamptz>,
        disk_total_bytes -> Nullable<Int8>,
        disk_available_bytes -> Nullable<Int8>,
        disk_usage_percent -> Nullable<Float4>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    token_blacklist (id) {
        id -> Int4,
        #[max_length = 255]
        jti -> Varchar,
        user_id -> Int4,
        #[max_length = 20]
        token_type -> Varchar,
        revoked_at -> Timestamp,
        expires_at -> Timestamp,
        #[max_length = 255]
        reason -> Nullable<Varchar>,
    }
}

diesel::table! {
    user_quotas (user_id) {
        user_id -> Int4,
        storage_limit_bytes -> Int8,
        storage_used_bytes -> Int8,
        bandwidth_limit_bytes -> Int8,
        bandwidth_used_bytes -> Int8,
        bandwidth_reset_at -> Timestamptz,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    users (id) {
        id -> Int4,
        email -> Varchar,
        password_hash -> Varchar,
        created_at -> Timestamptz,
    }
}

diesel::joinable!(file_access_logs -> files (file_id));
diesel::joinable!(file_access_logs -> users (user_id));
diesel::joinable!(files -> users (owner_user_id));
diesel::joinable!(image_variants -> files (file_id));
diesel::joinable!(refresh_tokens -> users (user_id));
diesel::joinable!(short_links -> files (file_id));
diesel::joinable!(short_links -> image_variants (variant_id));
diesel::joinable!(token_blacklist -> users (user_id));
diesel::joinable!(user_quotas -> users (user_id));

diesel::allow_tables_to_appear_in_same_query!(
    file_access_logs,
    file_locations,
    files,
    image_variants,
    refresh_tokens,
    short_links,
    storage_nodes,
    token_blacklist,
    user_quotas,
    users,
);
