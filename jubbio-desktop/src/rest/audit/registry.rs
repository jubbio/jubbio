//! The GET requests whose responses the live audit compares with their types.
#[allow(clippy::type_complexity)]
pub const AUDIT: &[(&str, fn(&serde_json::Value) -> Vec<String>)] = &[
    ("2fa.check2FAStatus#1", |value| {
        crate::rest::audit::check::<crate::rest::two_fa::Check2FAStatusResponse>(value)
    }),
    ("apps.appsAPI.catalog#1", |value| {
        crate::rest::audit::check::<crate::rest::apps::AppsAPICatalogResponse>(value)
    }),
    ("apps.appsAPI.installations#1", |value| {
        crate::rest::audit::check::<crate::rest::apps::AppsAPIInstallationsResponse>(value)
    }),
    ("apps.appsAPI.versions#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::apps::AppsAPIVersionsResponse>>(value)
    }),
    ("auditLog.getAuditLogs#1", |value| {
        crate::rest::audit::check::<crate::rest::audit_log::AuditLogListResponse>(value)
    }),
    ("auditLog.getAuditLogDetail#1", |value| {
        crate::rest::audit::check::<crate::rest::audit_log::AuditLogDetailResponse>(value)
    }),
    ("auditLog.getPermissionAuditLogs#1", |value| {
        crate::rest::audit::check::<crate::rest::audit_log::PermissionAuditLogResponse>(value)
    }),
    ("auditLog.getSecurityAuditLogs#1", |value| {
        crate::rest::audit::check::<crate::rest::audit_log::SecurityAuditLogResponse>(value)
    }),
    ("auditLog.getAuditLogSummary#1", |value| {
        crate::rest::audit::check::<crate::rest::audit_log::AuditLogSummaryResponse>(value)
    }),
    ("auth.AuthAPI.getMe#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::User>(value)
    }),
    ("auth.AuthAPI.verifyResetToken#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::AuthAPIVerifyResetTokenResponse>(value)
    }),
    ("auth.AuthAPI.getMetadata#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::AuthAPIGetMetadataResponse>(value)
    }),
    ("auth.AuthAPI.getSessions#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::AuthAPIGetSessionsResponse>(value)
    }),
    ("auth.AuthAPI.checkUsername#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::AuthAPICheckUsernameResponse>(value)
    }),
    ("auth.AuthAPI.verifyEmail#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::AuthAPIVerifyEmailResponse>(value)
    }),
    ("auth.AuthAPI.getBlockedUsers#1", |value| {
        crate::rest::audit::check::<crate::rest::auth::BlockedUsersResponse>(value)
    }),
    ("badge.badgeAPI.getOwnBadges#1", |value| {
        crate::rest::audit::check::<crate::rest::badge::ManagedBadgesResponse>(value)
    }),
    ("badge.badgeAPI.getUserBadges#1", |value| {
        crate::rest::audit::check::<crate::rest::badge::UserBadgesResponse>(value)
    }),
    ("changelog.fetchLatestChangelog#1", |value| {
        crate::rest::audit::check::<crate::rest::changelog::FetchLatestChangelogResponse>(value)
    }),
    ("changelog.fetchChangelogHistory#1", |value| {
        crate::rest::audit::check::<crate::rest::changelog::ChangelogHistoryPage>(value)
    }),
    ("changelog.fetchChangelogEntry#1", |value| {
        crate::rest::audit::check::<crate::rest::changelog::FetchChangelogEntryResponse>(value)
    }),
    ("channels.getChannelUrl#1", |value| {
        crate::rest::audit::check::<crate::rest::channels::ChannelUrl>(value)
    }),
    ("channels.getChannelDetails#1", |value| {
        crate::rest::audit::check::<crate::rest::channels::ChannelDetailsResponse>(value)
    }),
    ("channels.getCategory#1", |value| {
        crate::rest::audit::check::<crate::rest::channels::Category>(value)
    }),
    ("channels.getChannelPermissions#1", |value| {
        crate::rest::audit::check::<crate::rest::channels::ChannelPermissionsResponse>(value)
    }),
    ("channels.getCategoryPermissions#1", |value| {
        crate::rest::audit::check::<crate::rest::channels::ChannelPermissionsResponse>(value)
    }),
    ("companion.getCompanion#1", |value| {
        crate::rest::audit::check::<crate::rest::companion::CompanionResponse>(value)
    }),
    ("companion.getCompanionCatalog#1", |value| {
        crate::rest::audit::check::<crate::rest::companion::CompanionCatalogResponse>(value)
    }),
    ("companion.getCompanionSnapshot#1", |value| {
        crate::rest::audit::check::<crate::rest::companion::GetCompanionSnapshotResponse>(value)
    }),
    ("connections.ConnectionsAPI.getProviders#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::connections::ConnectionProvider>>(value)
    }),
    ("connections.ConnectionsAPI.getUserConnections#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::connections::UserConnection>>(value)
    }),
    ("connections.ConnectionsAPI.authorize#1", |value| {
        crate::rest::audit::check::<crate::rest::connections::ConnectionsAPIAuthorizeResponse>(value)
    }),
    ("connections.ConnectionsAPI.getUserPublicConnections#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::connections::UserConnection>>(value)
    }),
    ("creators.getCreatorHome#1", |value| {
        crate::rest::audit::check::<crate::rest::startup::StartupResponse>(value)
    }),
    ("creators.getCreatorSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::creators::CreatorSettings>(value)
    }),
    ("creators.getLiveCreators#1", |value| {
        crate::rest::audit::check::<crate::rest::creators::GetLiveCreatorsResponse>(value)
    }),
    ("creators.getFeaturedCreators#1", |value| {
        crate::rest::audit::check::<crate::rest::creators::GetFeaturedCreatorsResponse>(value)
    }),
    ("developer.getApplications#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::GetApplicationsResponse>(value)
    }),
    ("developer.getApplication#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::ApplicationResponse>(value)
    }),
    ("developer.getOAuth2Settings#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::OAuth2SettingsResponse>(value)
    }),
    ("developer.getBotSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::BotSettingsResponse>(value)
    }),
    ("developer.listSlashCommands#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::developer::SlashCommand>>(value)
    }),
    ("developer.getInteractionEndpointSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::InteractionEndpointSettings>(value)
    }),
    ("developer.getPublicApplications#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::GetPublicApplicationsResponse>(value)
    }),
    ("developer.getPublicApplication#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::PublicApplication>(value)
    }),
    ("developer.getPublicApplicationCommands#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::developer::PublicApplicationCommand>>(value)
    }),
    ("developer.getOAuth2AuthorizeInfo#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::OAuth2AuthorizeInfo>(value)
    }),
    ("developer.getStoreListingEligibility#1", |value| {
        crate::rest::audit::check::<crate::rest::developer::StoreListingEligibility>(value)
    }),
    ("devices.getDevices#1", |value| {
        crate::rest::audit::check::<crate::rest::devices::DevicesResponse>(value)
    }),
    ("discovery.getDiscoveryCategories#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::types::discovery::DiscoveryCategory>>(value)
    }),
    ("discovery.searchDiscoveryGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::types::discovery::DiscoveryResponse>(value)
    }),
    ("discovery.getDiscoveryGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::types::discovery::DiscoveryResponse>(value)
    }),
    ("discovery.getGuildDiscoverySettings#1", |value| {
        crate::rest::audit::check::<crate::rest::types::discovery::GuildDiscoverySettingsData>(value)
    }),
    ("discovery.getGuildDiscoveryEligibility#1", |value| {
        crate::rest::audit::check::<crate::rest::types::discovery::DiscoveryEligibility>(value)
    }),
    ("discovery.getFeaturedGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::types::discovery::FeaturedGuildsResponse>(value)
    }),
    ("dm.getGroupDMMembers#1", |value| {
        crate::rest::audit::check::<crate::rest::dm::GroupDMMembersResponse>(value)
    }),
    ("dm.getGroupDMMemberDetails#1", |value| {
        crate::rest::audit::check::<crate::rest::dm::GroupDMMemberDetailsResponse>(value)
    }),
    ("dm.getDMMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::dm::GetDMMessagesResponse>(value)
    }),
    ("dm.getDMChannels#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::dm::DMChannel>>(value)
    }),
    ("dm.getDMChannelByUserId#1", |value| {
        crate::rest::audit::check::<crate::rest::dm::GetDMChannelResponse>(value)
    }),
    ("dm.getBlockedGroups#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::dm::BlockedGroup>>(value)
    }),
    ("dm.getDMPinnedMessages#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::dm::DMMessageItem>>(value)
    }),
    ("emojis.listGuildEmojis#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::types::emoji::GuildEmoji>>(value)
    }),
    ("emojis.getGuildEmoji#1", |value| {
        crate::rest::audit::check::<crate::rest::types::emoji::GuildEmoji>(value)
    }),
    ("favoriteGifs.getFavoriteGifs#1", |value| {
        crate::rest::audit::check::<crate::rest::favorite_gifs::FavoriteGifsResponse>(value)
    }),
    ("forum.getForumPosts#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::ApiResponse<crate::rest::types::forum::PaginatedForumResponse>>(
            value,
        )
    }),
    ("forum.getForumPost#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::ApiResponse<crate::rest::types::forum::ForumPost>>(value)
    }),
    ("forum.getForumTags#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::ApiResponse<Option<Vec<crate::rest::types::forum::ForumTag>>>>(
            value,
        )
    }),
    ("forum.getForumSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::ApiResponse<crate::rest::types::forum::ForumSettings>>(value)
    }),
    ("forum.searchForumPosts#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::ApiResponse<crate::rest::types::forum::PaginatedForumResponse>>(
            value,
        )
    }),
    ("forum.getSubscribedPosts#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::GetSubscribedPostsResponse>(value)
    }),
    ("forum.getForumReadStatesLegacy#1", |value| {
        crate::rest::audit::check::<crate::rest::forum::GetForumReadStatesLegacyResponse>(value)
    }),
    ("friends.getFriendList#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::FriendListResponse>(value)
    }),
    ("friends.searchFriends#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::FriendListResponse>(value)
    }),
    ("friends.getFriendRequests#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::GetFriendRequestsResponse>(value)
    }),
    ("friends.getSentFriendRequests#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::GetSentFriendRequestsResponse>(value)
    }),
    ("friends.getPendingFriendRequestsCount#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::GetPendingFriendRequestsCountResponse>(value)
    }),
    ("friends.getFriendSuggestions#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::GetFriendSuggestionsResponse>(value)
    }),
    ("friends.getMutualFriends#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::GetMutualFriendsResponse>(value)
    }),
    ("friends.getFriendNote#1", |value| {
        crate::rest::audit::check::<crate::rest::friends::GetFriendNoteResponse>(value)
    }),
    ("fuel.getUserFuel#1", |value| {
        crate::rest::audit::check::<crate::rest::types::fuel::UserFuelState>(value)
    }),
    ("fuel.getGuildFuelStatus#1", |value| {
        crate::rest::audit::check::<crate::rest::types::fuel::GuildFuelStatus>(value)
    }),
    ("fuel.getGuildBoosters#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::types::fuel::GuildBooster>>(value)
    }),
    ("gameActivity.GameActivityAPI.getProcessCatalog#1", |value| {
        crate::rest::audit::check::<crate::rest::game_activity::ProcessCatalogResponse>(value)
    }),
    ("gameActivity.GameActivityAPI.getSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::game_activity::GameSettingsResponse>(value)
    }),
    ("gameActivity.GameActivityAPI.searchGames#1", |value| {
        crate::rest::audit::check::<crate::rest::game_activity::GameActivityAPISearchGamesResponse>(value)
    }),
    ("guilds.listGuilds#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::guilds::ListGuildsResponseItem>>(value)
    }),
    ("guilds.getBannedMembers#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetBannedMembersResponse>(value)
    }),
    ("guilds.getRestorableGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::RestorableGuildsResponse>(value)
    }),
    ("guilds.searchGuildMembers#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::guilds::GuildMemberListItem>>(value)
    }),
    ("guilds.getGuildMembers#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetGuildMembersResponse>(value)
    }),
    ("guilds.getGuildOwner#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GuildOwnerResponse>(value)
    }),
    ("guilds.getGuildMemberDetail#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GuildMemberDetail>(value)
    }),
    ("guilds.getMemberEffectivePermissions#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::MemberEffectivePermissions>(value)
    }),
    ("guilds.getGuildGeneralSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GuildGeneralSettings>(value)
    }),
    ("guilds.getGuildRoles#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetGuildRolesResponse>(value)
    }),
    ("guilds.getMembersByRole#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::RoleMembersResponse>(value)
    }),
    ("guilds.listPublicGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::PublicGuildsResponse>(value)
    }),
    ("guilds.getMutualGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetMutualGuildsResponse>(value)
    }),
    ("guilds.getServerProfile#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetServerProfileResponse>(value)
    }),
    ("guilds.getApplicationQuestions#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetApplicationQuestionsResponse>(value)
    }),
    ("guilds.getGuildApplications#1", |value| {
        crate::rest::audit::check::<crate::rest::guilds::GetGuildApplicationsResponse>(value)
    }),
    ("inbox.getUnreadMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::inbox::GetUnreadsResponse>(value)
    }),
    ("inbox.getRecentMentions#1", |value| {
        crate::rest::audit::check::<crate::rest::inbox::GetMentionsResponse>(value)
    }),
    ("inbox.getUnreadMentionCount#1", |value| {
        crate::rest::audit::check::<crate::rest::inbox::UnreadMentionCountResponse>(value)
    }),
    ("inbox.getBookmarks#1", |value| {
        crate::rest::audit::check::<crate::rest::inbox::GetBookmarksResponse>(value)
    }),
    ("inbox.checkBookmark#1", |value| {
        crate::rest::audit::check::<crate::rest::inbox::CheckBookmarkResponse>(value)
    }),
    ("instanceApi.getInstanceGuilds#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_api::InstanceGuildsResponse>(value)
    }),
    ("instanceApi.getInstanceGuild#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_api::InstanceGuildResponse>(value)
    }),
    ("instanceApi.getInstanceChannels#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::instance_api::InstanceCategoryResponse>>(value)
    }),
    ("instanceApi.getInstanceMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_api::InstanceMessagesResponse>(value)
    }),
    ("instanceApi.getInstancePinnedMessages#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::instance_api::InstanceMessageResponse>>(value)
    }),
    ("instanceApi.getInstanceMembers#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_api::InstanceMembersResponse>(value)
    }),
    ("instanceApi.getInstanceMember#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_api::InstanceMemberResponse>(value)
    }),
    ("instanceApi.getInstanceRoles#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::instance_api::InstanceRoleResponse>>(value)
    }),
    ("instanceApi.getInstanceInvites#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::instance_api::InstanceInviteResponse>>(value)
    }),
    ("instanceApi.searchInstanceMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_api::InstanceSearchResult>(value)
    }),
    ("instanceMessage.getInstanceChannelMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::message::GetChannelMessagesResponse>(value)
    }),
    ("instanceMessage.getInstanceGuildMembers#1", |value| {
        crate::rest::audit::check::<crate::rest::instance_message::GetInstanceGuildMembersResponse>(value)
    }),
    ("invites.getGuildInvites#1", |value| {
        crate::rest::audit::check::<crate::rest::invites::GetInvitesResponse>(value)
    }),
    ("invites.getInviteByCode#1", |value| {
        crate::rest::audit::check::<crate::rest::invites::GetInviteByCodeResponse>(value)
    }),
    ("invites.getInviteByCode#2", |value| {
        crate::rest::audit::check::<crate::rest::invites::GetInviteByCodeResponse>(value)
    }),
    ("message.getChannelMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::message::GetChannelMessagesResponse>(value)
    }),
    ("message.getPinnedMessages#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::message::ApiMessageItem>>(value)
    }),
    ("moderation.moderationRequest#1", |value| {
        crate::rest::audit::check::<crate::rest::moderation::ModerationRequestResponse>(value)
    }),
    ("moderation.getModerationStatus#1", |value| {
        crate::rest::audit::check::<crate::rest::Data<crate::rest::moderation::ModerationStatus>>(value)
    }),
    ("nameStyle.nameStyleAPI.getBatch#1", |value| {
        crate::rest::audit::check::<crate::rest::name_style::NameStyleAPIGetBatchResponse>(value)
    }),
    ("onboarding.getOnboarding#1", |value| {
        crate::rest::audit::check::<crate::rest::onboarding::OnboardingData>(value)
    }),
    ("onboarding.getOnboardingDraft#1", |value| {
        crate::rest::audit::check::<crate::rest::onboarding::GetOnboardingDraftResponse>(value)
    }),
    ("partnership.PartnershipAPI.getStatus#1", |value| {
        crate::rest::audit::check::<crate::rest::partnership::PartnershipStatusResponse>(value)
    }),
    ("payments.getCheckoutResult#1", |value| {
        crate::rest::audit::check::<crate::rest::payments::CheckoutResult>(value)
    }),
    ("polls.getPollDetail#1", |value| {
        crate::rest::audit::check::<crate::rest::polls::Poll>(value)
    }),
    ("polls.getPollVoters#1", |value| {
        crate::rest::audit::check::<crate::rest::polls::PollVotersResponse>(value)
    }),
    ("reactions.getReactionSummary#1", |value| {
        crate::rest::audit::check::<crate::rest::reactions::ReactionSummary>(value)
    }),
    ("reactions.getReactionDetails#1", |value| {
        crate::rest::audit::check::<crate::rest::reactions::ReactionDetailsResponse>(value)
    }),
    ("referrals.referralAPI.summary#1", |value| {
        crate::rest::audit::check::<crate::rest::referrals::ReferralSummary>(value)
    }),
    ("scheduledMessages.listScheduledMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::scheduled_messages::ListScheduledMessagesResponse>(value)
    }),
    ("search.searchGuildMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::search::SearchResponse>(value)
    }),
    ("search.searchDMMessages#1", |value| {
        crate::rest::audit::check::<crate::rest::search::SearchResponse>(value)
    }),
    ("search.getMemberMessageHistory#1", |value| {
        crate::rest::audit::check::<crate::rest::search::GetMemberMessageHistoryResponse>(value)
    }),
    ("sessions.getSessions#1", |value| {
        crate::rest::audit::check::<crate::rest::sessions::SessionsResponse>(value)
    }),
    ("sessions.getSessionStats#1", |value| {
        crate::rest::audit::check::<crate::rest::sessions::SessionStats>(value)
    }),
    ("sessions.getDeviceActivity#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::sessions::DeviceActivity>>(value)
    }),
    ("sessions.getSessionLimit#1", |value| {
        crate::rest::audit::check::<crate::rest::sessions::SessionLimit>(value)
    }),
    ("settings.SettingsAPI.getSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::settings::UserWithSettings>(value)
    }),
    ("soundboard.listGuildSounds#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::types::soundboard::GuildSound>>(value)
    }),
    ("startup.inboxBootstrap#1", |value| {
        crate::rest::audit::check::<crate::rest::startup::StartupResponse>(value)
    }),
    ("subscriptions.getPlans#1", |value| {
        crate::rest::audit::check::<crate::rest::subscriptions::GetPlansResponse>(value)
    }),
    ("subscriptions.getSubscriptionStatus#1", |value| {
        crate::rest::audit::check::<crate::rest::subscriptions::StatusResponse>(value)
    }),
    ("subscriptions.getPayments#1", |value| {
        crate::rest::audit::check::<crate::rest::subscriptions::GetPaymentsResponse>(value)
    }),
    ("subscriptions.validateGiftCode#1", |value| {
        crate::rest::audit::check::<crate::rest::subscriptions::GiftValidation>(value)
    }),
    ("templates.getTemplateByCode#1", |value| {
        crate::rest::audit::check::<crate::rest::types::template::TemplateResponse>(value)
    }),
    ("templates.getGuildTemplate#1", |value| {
        crate::rest::audit::check::<crate::rest::types::template::TemplateResponse>(value)
    }),
    ("tenor.getFeaturedGifs#1", |value| {
        crate::rest::audit::check::<crate::rest::types::tenor::TenorFeaturedResponse>(value)
    }),
    ("tenor.searchGifs#1", |value| {
        crate::rest::audit::check::<crate::rest::types::tenor::TenorSearchResponse>(value)
    }),
    ("tenor.getAutocompleteSuggestions#1", |value| {
        crate::rest::audit::check::<crate::rest::types::tenor::TenorAutocompleteResponse>(value)
    }),
    ("tenor.getSearchSuggestions#1", |value| {
        crate::rest::audit::check::<crate::rest::types::tenor::TenorSearchSuggestionsResponse>(value)
    }),
    ("tenor.getCategories#1", |value| {
        crate::rest::audit::check::<crate::rest::types::tenor::TenorCategoriesResponse>(value)
    }),
    ("tenor.getTrendingTerms#1", |value| {
        crate::rest::audit::check::<crate::rest::types::tenor::TenorTrendingTermsResponse>(value)
    }),
    ("unread.getChannelUnread#1", |value| {
        crate::rest::audit::check::<crate::rest::types::unread::ChannelUnreadResponse>(value)
    }),
    ("unread.getGuildUnreadSummary#1", |value| {
        crate::rest::audit::check::<crate::rest::types::unread::GuildUnreadSummaryResponse>(value)
    }),
    ("unread.getGuildNotificationSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::types::unread::GuildNotificationSettings>(value)
    }),
    ("unread.getChannelNotificationSettings#1", |value| {
        crate::rest::audit::check::<crate::rest::types::unread::ChannelNotificationSettings>(value)
    }),
    ("user.getPrivacySettings#1", |value| {
        crate::rest::audit::check::<crate::rest::user::PrivacyDashboardResponse>(value)
    }),
    ("version.getVersionInfo#1", |value| {
        crate::rest::audit::check::<crate::rest::version::VersionInfo>(value)
    }),
    ("voice.getWatchState#1", |value| {
        crate::rest::audit::check::<crate::rest::voice::WatchSnapshot>(value)
    }),
    ("webhooks.getChannelWebhooks#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::webhooks::Webhook>>(value)
    }),
    ("webhooks.getWebhookDetails#1", |value| {
        crate::rest::audit::check::<crate::rest::webhooks::Webhook>(value)
    }),
    (
        "src/components/app/home/dashboard/WeatherWidget.tsx.fetchForecast#1",
        |value| {
            crate::rest::audit::check::<crate::rest::components::app::home::dashboard::weather_widget::Forecast>(value)
        },
    ),
    (
        "src/components/app/message/textEditorUtils/useMentionAutocomplete.ts.useMentionAutocomplete#1",
        |value| {
            crate::rest::audit::check::<
                crate::rest::components::app::message::text_editor_utils::types::MentionablesResponse,
            >(value)
        },
    ),
    (
        "src/components/app/message/textEditorUtils/useSlashCommandAutocomplete.ts.useSlashCommandAutocomplete#1",
        |value| crate::rest::audit::check::<Vec<crate::rest::developer::SlashCommand>>(value),
    ),
    ("src/hooks/useBotInstallGuilds.ts.fetchBotInstallGuilds#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::hooks::use_bot_install_guilds::BotInstallGuild>>(value)
    }),
    (
        "src/hooks/useInstanceServerData.ts.useInstanceServerData.fetchData#1",
        |value| {
            crate::rest::audit::check::<crate::rest::hooks::use_instance_server_data::UseInstanceServerDataReturn>(
                value,
            )
        },
    ),
    (
        "src/hooks/useInstanceServerData.ts.useInstanceServerData.fetchData#2",
        |value| {
            crate::rest::audit::check::<crate::rest::hooks::use_instance_server_data::UseInstanceServerDataReturn>(
                value,
            )
        },
    ),
    (
        "src/hooks/useInstanceServerData.ts.useInstanceServerData.fetchMembers#1",
        |value| {
            crate::rest::audit::check::<crate::rest::hooks::use_instance_server_data::UseInstanceServerDataReturn>(
                value,
            )
        },
    ),
    (
        "src/services/voice/screenSharePolicy.ts.fetchScreenSharePolicy#1",
        |value| {
            crate::rest::audit::check::<crate::rest::services::voice::screen_share_policy::ScreenSharePolicy>(value)
        },
    ),
    ("src/stores/instanceStore.ts.loadChannelMessages#1", |value| {
        crate::rest::audit::check::<Vec<crate::rest::stores::instance_store::InstanceChannelMessage>>(value)
    }),
    ("src/stores/notificationInboxStore.ts.refresh#1", |value| {
        crate::rest::audit::check::<crate::rest::services::inbox::model::InboxMarkers>(value)
    }),
    ("src/stores/notificationInboxStore.ts.refresh#2", |value| {
        crate::rest::audit::check::<crate::rest::stores::notification_inbox_store::InboxState>(value)
    }),
    ("src/stores/notificationInboxStore.ts.refresh#3", |value| {
        crate::rest::audit::check::<crate::rest::stores::notification_inbox_store::CommunityInvitesResponse>(value)
    }),
    ("src/stores/notificationInboxStore.ts.refresh#4", |value| {
        crate::rest::audit::check::<crate::rest::stores::notification_inbox_store::InviteMessagesResponse>(value)
    }),
];
