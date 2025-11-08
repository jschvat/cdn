// @generated automatically by Diesel CLI.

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
    users (id) {
        id -> Int4,
        email -> Varchar,
        password_hash -> Varchar,
        created_at -> Timestamptz,
    }
}

diesel::joinable!(files -> users (owner_user_id));
diesel::joinable!(image_variants -> files (file_id));
diesel::joinable!(refresh_tokens -> users (user_id));
diesel::joinable!(short_links -> files (file_id));
diesel::joinable!(short_links -> image_variants (variant_id));

diesel::allow_tables_to_appear_in_same_query!(
    file_locations,
    files,
    image_variants,
    refresh_tokens,
    short_links,
    users,
);
