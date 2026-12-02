//! Match the web access queue: coalesce bursts, serialize requests, retain in-flight changes.
use super::*;

impl HomeView {
    pub(crate) fn queue_guild_permission_refresh(&mut self, guild: &str, cx: &mut Context<Self>) {
        self.schedule_guild_permission_refresh(guild, 0, cx);
    }
    fn schedule_guild_permission_refresh(&mut self, guild: &str, retry: u8, cx: &mut Context<Self>) {
        if !self.guild_access_sync.pending.contains(guild) || !self.guild_access_sync.queued.insert(guild.to_owned()) {
            return;
        }
        let guild = guild.to_owned();
        let generation = self.realtime.generation;
        let epoch = self.channel_sync.snapshot_epoch();
        cx.spawn(async move|this,cx|{
            gpui::Timer::after(std::time::Duration::from_millis(400)).await;
            let _=this.update(cx,|this,cx|{
                if this.realtime.generation!=generation||this.channel_sync.snapshot_epoch()!=epoch{return;}
                if !this.guild_access_sync.pending.contains(&guild){this.guild_access_sync.queued.remove(&guild);return;}
                let Some(user)=this.data().filter(|d|d.guilds.iter().any(|g|g.id==guild)).map(|d|d.me.id.to_string()) else {this.guild_access_sync.queued.remove(&guild);return;};
                let revision=this.guild_access_sync.revisions.get(&guild).copied().unwrap_or(0);let target=guild.clone();
                this.run_in_background(move|api|crate::rest::guilds::get_member_effective_permissions(&api,&target,&user,None),move|this,result,cx|{
                    if this.channel_sync.snapshot_epoch()!=epoch{return;}
                    this.guild_access_sync.queued.remove(&guild);
                    if !this.guild_access_sync.pending.contains(&guild)||!this.data().is_some_and(|d|d.guilds.iter().any(|g|g.id==guild)){return;}
                    if this.guild_access_sync.revisions.get(&guild).copied().unwrap_or(0)!=revision {
                        this.queue_guild_permission_refresh(&guild,cx);return;
                    }
                    match result {
                        Ok(reply)=>{
                            this.stores.permissions.insert(guild.clone(),serde_json::json!({"bits":reply.permissions,"is_owner":reply.is_owner.unwrap_or(false),"is_owner_perm":reply.is_owner_perm.unwrap_or(false),"owner_bypass":reply.owner_bypass.unwrap_or(false)}));
                            this.guild_access_sync.pending.remove(&guild);
                            this.message_ui.permission_cache=None;
                            this.refresh_rail_permissions(cx);
                        }
                        Err(_)=>{if retry==0 {this.schedule_guild_permission_refresh(&guild,1,cx);}}
                    }
                },cx);
            });
        }).detach();
    }
}
